//! Running external tools with a timeout, behind a trait so the backends can be
//! tested with canned output.

use retrolaunch_core::services::{ServiceError, ServiceResult};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Captured result of a finished command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    /// `Ok(())` when the command succeeded, otherwise its reason.
    pub fn success_or_reason(&self) -> ServiceResult<()> {
        if self.success { Ok(()) } else { Err(ServiceError::Failed(self.reason())) }
    }

    /// Last non-empty line of stderr (or stdout): the tool's own explanation of a failure.
    pub fn reason(&self) -> String {
        let pick = |s: &str| s.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
        pick(&self.stderr).or_else(|| pick(&self.stdout)).unwrap_or_else(|| "the command failed".into())
    }
}

pub trait Runner: Send + Sync {
    /// Runs `program args`, optionally feeding `stdin`, killing it after `timeout`.
    /// A missing program is [`ServiceError::Unavailable`].
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>, timeout: Duration) -> ServiceResult<Output>;

    /// Runs a command and fails with its reason unless it succeeds.
    fn ok(&self, program: &str, args: &[&str], timeout: Duration) -> ServiceResult<Output> {
        let out = self.run(program, args, None, timeout)?;
        if out.success { Ok(out) } else { Err(ServiceError::Failed(out.reason())) }
    }
}

/// Default timeout for quick queries.
pub const QUICK: Duration = Duration::from_secs(5);

/// Runs real processes with `LC_ALL=C` so output is parseable.
pub struct SystemRunner;

fn drain<R: Read + Send + 'static>(mut r: R) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        // A read error just truncates the capture; the exit status is what matters.
        let _ = r.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>, timeout: Duration) -> ServiceResult<Output> {
        let mut child = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => ServiceError::Unavailable(program.to_string()),
                _ => ServiceError::Failed(format!("{program}: {e}")),
            })?;
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            // The tool may exit before reading everything; that is reported by its status.
            let _ = pipe.write_all(text.as_bytes());
        }
        let out = child.stdout.take().map(drain);
        let err = child.stderr.take().map(drain);
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if start.elapsed() >= timeout => {
                    // Already gone is as good as killed.
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => thread::sleep(Duration::from_millis(15)),
                Err(e) => return Err(ServiceError::Failed(format!("{program}: {e}"))),
            }
        };
        let join = |h: Option<thread::JoinHandle<String>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
        let (stdout, stderr) = (join(out), join(err));
        match status {
            Some(s) => Ok(Output { success: s.success(), stdout, stderr }),
            None => Err(ServiceError::Failed(format!("{program} timed out"))),
        }
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Canned runner: matches the command line by prefix and records every call.
    #[derive(Default)]
    pub struct FakeRunner {
        pub replies: Vec<(String, Output)>,
        pub calls: Mutex<Vec<String>>,
        pub stdins: Mutex<Vec<String>>,
    }

    impl FakeRunner {
        pub fn with(mut self, prefix: &str, ok: bool, stdout: &str) -> Self {
            self.replies.push((prefix.to_string(), Output { success: ok, stdout: stdout.to_string(), stderr: String::new() }));
            self
        }
        pub fn calls(&self) -> Vec<String> {
            self.calls.lock().map(|c| c.clone()).unwrap_or_default()
        }
    }

    impl Runner for FakeRunner {
        fn run(&self, program: &str, args: &[&str], stdin: Option<&str>, _: Duration) -> ServiceResult<Output> {
            let line = std::iter::once(program).chain(args.iter().copied()).collect::<Vec<_>>().join(" ");
            if let Ok(mut c) = self.calls.lock() {
                c.push(line.clone());
            }
            if let (Some(s), Ok(mut v)) = (stdin, self.stdins.lock()) {
                v.push(s.to_string());
            }
            // Longest matching prefix wins.
            self.replies
                .iter()
                .filter(|(p, _)| line.starts_with(p.as_str()))
                .max_by_key(|(p, _)| p.len())
                .map(|(_, o)| o.clone())
                .ok_or_else(|| ServiceError::Unavailable(program.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_and_captures() {
        let o = SystemRunner.run("sh", &["-c", "echo out; echo err >&2; exit 3"], None, QUICK).unwrap_or_default();
        assert!(!o.success);
        assert_eq!(o.stdout.trim(), "out");
        assert_eq!(o.reason(), "err");
    }

    #[test]
    fn feeds_stdin() {
        let o = SystemRunner.run("cat", &[], Some("hello"), QUICK).unwrap_or_default();
        assert_eq!(o.stdout, "hello");
    }

    #[test]
    fn missing_program_is_unavailable() {
        let e = SystemRunner.run("definitely-not-a-program-xyz", &[], None, QUICK);
        assert!(matches!(e, Err(ServiceError::Unavailable(_))));
    }

    #[test]
    fn times_out() {
        let e = SystemRunner.run("sleep", &["5"], None, Duration::from_millis(100));
        assert!(matches!(e, Err(ServiceError::Failed(m)) if m.contains("timed out")));
    }
}

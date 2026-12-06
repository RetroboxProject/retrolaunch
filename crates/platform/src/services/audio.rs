//! Audio backends: PipeWire (`wpctl`, preferred) and PulseAudio (`pactl`).

use super::runner::{Runner, QUICK};
use retrolaunch_core::services::audio::{self, AudioState, Direction};
use retrolaunch_core::services::{AudioService, ServiceError, ServiceResult};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Players tried, in order, for the test tone.
const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    PipeWire,
    Pulse,
}

pub struct Audio {
    run: Arc<dyn Runner>,
    kind: Kind,
    /// Where the test tone is written.
    cache: PathBuf,
}

impl Audio {
    /// PipeWire first, then PulseAudio; `None` when neither answers.
    pub fn detect(run: Arc<dyn Runner>, cache: PathBuf) -> Option<Self> {
        let kind = if run.ok("wpctl", &["status"], QUICK).is_ok() {
            Kind::PipeWire
        } else if run.ok("pactl", &["info"], QUICK).is_ok() {
            Kind::Pulse
        } else {
            return None;
        };
        Some(Self { run, kind, cache })
    }

    fn id(&self, id: &str) -> ServiceResult<()> {
        let ok = match self.kind {
            Kind::PipeWire => !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()),
            Kind::Pulse => !id.is_empty() && !id.starts_with('-'),
        };
        if ok { Ok(()) } else { Err(ServiceError::Failed("invalid audio device".into())) }
    }

    fn pactl_kind(dir: Direction) -> (&'static str, &'static str) {
        match dir {
            Direction::Output => ("sink", "Sink"),
            Direction::Input => ("source", "Source"),
        }
    }
}

impl AudioService for Audio {
    fn state(&self) -> ServiceResult<AudioState> {
        match self.kind {
            Kind::PipeWire => Ok(audio::parse_wpctl_status(&self.run.ok("wpctl", &["status"], QUICK)?.stdout)),
            Kind::Pulse => {
                let read = |dir: Direction| -> ServiceResult<Vec<audio::AudioDevice>> {
                    let (word, title) = Self::pactl_kind(dir);
                    let list = self.run.ok("pactl", &["list", &format!("{word}s")], QUICK)?.stdout;
                    let default = self.run.ok("pactl", &[&format!("get-default-{word}")], QUICK)?.stdout;
                    Ok(audio::parse_pactl_list(&list, title, default.trim()))
                };
                Ok(AudioState { sinks: read(Direction::Output)?, sources: read(Direction::Input)? })
            }
        }
    }

    fn set_default(&self, dir: Direction, id: &str) -> ServiceResult<()> {
        self.id(id)?;
        match self.kind {
            Kind::PipeWire => self.run.ok("wpctl", &["set-default", id], QUICK),
            Kind::Pulse => self.run.ok("pactl", &[&format!("set-default-{}", Self::pactl_kind(dir).0), id], QUICK),
        }
        .map(|_| ())
    }

    fn set_volume(&self, dir: Direction, id: &str, percent: u8) -> ServiceResult<()> {
        self.id(id)?;
        match self.kind {
            Kind::PipeWire => self.run.ok("wpctl", &["set-volume", id, &audio::wpctl_volume(percent)], QUICK),
            Kind::Pulse => self.run.ok("pactl", &[&format!("set-{}-volume", Self::pactl_kind(dir).0), id, &format!("{percent}%")], QUICK),
        }
        .map(|_| ())
    }

    fn toggle_mute(&self, dir: Direction, id: &str) -> ServiceResult<()> {
        self.id(id)?;
        match self.kind {
            Kind::PipeWire => self.run.ok("wpctl", &["set-mute", id, "toggle"], QUICK),
            Kind::Pulse => self.run.ok("pactl", &[&format!("set-{}-mute", Self::pactl_kind(dir).0), id, "toggle"], QUICK),
        }
        .map(|_| ())
    }

    fn play_test(&self) -> ServiceResult<()> {
        std::fs::create_dir_all(&self.cache).map_err(|e| ServiceError::Failed(e.to_string()))?;
        let file = self.cache.join("test-tone.wav");
        std::fs::write(&file, audio::test_tone_wav(660.0, 700)).map_err(|e| ServiceError::Failed(e.to_string()))?;
        let path = file.to_string_lossy().into_owned();
        for player in PLAYERS {
            match self.run.run(player, &[&path], None, Duration::from_secs(5)) {
                Ok(o) if o.success => return Ok(()),
                Ok(o) => return Err(ServiceError::Failed(o.reason())),
                Err(ServiceError::Unavailable(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(ServiceError::Unavailable("an audio player (pw-play, paplay or aplay)".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    const WPCTL: &str = "Audio\n ├─ Sinks:\n │  *  107. HDMI   [vol: 0.41]\n │  \n ├─ Sources:\n │  *   46. Mic   [vol: 0.20]\n";

    fn pw(r: FakeRunner) -> (Audio, Arc<FakeRunner>) {
        let r = Arc::new(r);
        (Audio { run: r.clone(), kind: Kind::PipeWire, cache: std::env::temp_dir() }, r)
    }

    #[test]
    fn prefers_pipewire() {
        let r = Arc::new(FakeRunner::default().with("wpctl status", true, WPCTL).with("pactl info", true, ""));
        let a = Audio::detect(r, std::env::temp_dir());
        assert!(matches!(a, Some(Audio { kind: Kind::PipeWire, .. })));
    }

    #[test]
    fn falls_back_to_pulse() {
        let r = Arc::new(FakeRunner::default().with("pactl info", true, ""));
        assert!(matches!(Audio::detect(r, std::env::temp_dir()), Some(Audio { kind: Kind::Pulse, .. })));
        assert!(Audio::detect(Arc::new(FakeRunner::default()), std::env::temp_dir()).is_none());
    }

    #[test]
    fn pipewire_commands() {
        let (a, r) = pw(FakeRunner::default().with("wpctl", true, WPCTL));
        assert!(a.set_default(Direction::Output, "34").is_ok());
        assert!(a.set_volume(Direction::Output, "34", 35).is_ok());
        assert!(a.toggle_mute(Direction::Input, "46").is_ok());
        assert_eq!(r.calls(), ["wpctl set-default 34", "wpctl set-volume 34 0.35", "wpctl set-mute 46 toggle"]);
        assert_eq!(a.state().unwrap_or_default().default_sink().map(|d| d.volume), Some(41));
    }

    #[test]
    fn rejects_bad_ids() {
        let (a, _) = pw(FakeRunner::default());
        assert!(a.set_default(Direction::Output, "--help").is_err());
        assert!(a.set_volume(Direction::Output, "", 10).is_err());
    }

    #[test]
    fn pulse_commands() {
        let r = Arc::new(FakeRunner::default().with("pactl", true, ""));
        let a = Audio { run: r.clone(), kind: Kind::Pulse, cache: std::env::temp_dir() };
        assert!(a.set_volume(Direction::Input, "mic", 50).is_ok());
        assert!(a.set_default(Direction::Output, "hdmi").is_ok());
        assert_eq!(r.calls(), ["pactl set-source-volume mic 50%", "pactl set-default-sink hdmi"]);
    }
}

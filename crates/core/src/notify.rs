//! Notifications: short messages stacked on screen. Anything that wants to tell
//! the user something (a saved file, an error, later a download with progress or
//! the track that started playing) pushes a [`Notice`]; the UI only draws
//! whatever [`Notices::visible`] returns. Long-lived notices (a download) keep
//! their id and are updated in place until they are dismissed.

use std::time::Duration;

/// How a notice looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warning,
    Error,
}

/// What the notice is about; the UI picks an icon from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    General,
    Download,
    Music,
}

/// Handle to update or dismiss a notice later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoticeId(u64);

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub id: NoticeId,
    pub level: Level,
    pub topic: Topic,
    pub text: String,
    /// Optional second line.
    pub detail: Option<String>,
    /// 0..=1 for notices that report progress.
    pub progress: Option<f32>,
    /// Seconds left; `None` stays until dismissed.
    remaining: Option<f32>,
}

/// Seconds an ordinary notice stays.
pub const DEFAULT_TTL: Duration = Duration::from_secs(3);
/// Most notices shown at once; older ones wait their turn.
pub const MAX_VISIBLE: usize = 4;

#[derive(Debug, Default)]
pub struct Notices {
    list: Vec<Notice>,
    next: u64,
}

impl Notices {
    /// Adds a notice that disappears after `ttl` (`None`: stays until dismissed).
    pub fn push(&mut self, level: Level, topic: Topic, text: impl Into<String>, ttl: Option<Duration>) -> NoticeId {
        let id = NoticeId(self.next);
        self.next += 1;
        self.list.push(Notice { id, level, topic, text: text.into(), detail: None, progress: None, remaining: ttl.map(|d| d.as_secs_f32()) });
        id
    }

    /// An ordinary short message.
    pub fn info(&mut self, text: impl Into<String>) -> NoticeId {
        self.push(Level::Info, Topic::General, text, Some(DEFAULT_TTL))
    }

    /// Changes the text/progress of a live notice; `false` when it is gone.
    pub fn update(&mut self, id: NoticeId, text: Option<String>, progress: Option<f32>) -> bool {
        let Some(n) = self.list.iter_mut().find(|n| n.id == id) else { return false };
        if let Some(t) = text {
            n.text = t;
        }
        if progress.is_some() {
            n.progress = progress.map(|p| p.clamp(0.0, 1.0));
        }
        true
    }

    pub fn dismiss(&mut self, id: NoticeId) {
        self.list.retain(|n| n.id != id);
    }

    /// Ages the notices by `dt` seconds and drops the expired ones.
    pub fn tick(&mut self, dt: f32) {
        // Only the notices on screen count down: queued ones start their time when shown.
        for n in self.list.iter_mut().take(MAX_VISIBLE) {
            if let Some(r) = n.remaining.as_mut() {
                *r -= dt;
            }
        }
        self.list.retain(|n| n.remaining.is_none_or(|r| r > 0.0));
    }

    /// The notices to draw, oldest first.
    pub fn visible(&self) -> &[Notice] {
        &self.list[..self.list.len().min(MAX_VISIBLE)]
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expire_after_their_time() {
        let mut n = Notices::default();
        n.info("saved");
        n.tick(2.0);
        assert_eq!(n.visible().len(), 1);
        n.tick(1.5);
        assert!(n.is_empty());
    }

    #[test]
    fn sticky_notices_update_until_dismissed() {
        let mut n = Notices::default();
        let id = n.push(Level::Info, Topic::Download, "Downloading", None);
        n.tick(100.0);
        assert!(n.update(id, Some("Downloading 40%".into()), Some(0.4)));
        assert_eq!(n.visible()[0].progress, Some(0.4));
        n.dismiss(id);
        assert!(!n.update(id, None, None));
    }

    #[test]
    fn only_the_visible_ones_age() {
        let mut n = Notices::default();
        for i in 0..MAX_VISIBLE + 2 {
            n.info(format!("n{i}"));
        }
        assert_eq!(n.visible().len(), MAX_VISIBLE);
        n.tick(3.5);
        // The first batch is gone and the queued ones now show, with their time intact.
        assert_eq!(n.visible().len(), 2);
        assert_eq!(n.visible()[0].text, format!("n{MAX_VISIBLE}"));
    }
}

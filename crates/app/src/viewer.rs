//! Full-screen PDF viewer for game manuals, magazines and documentation.
//! Pages are rendered by `retrolaunch_core::manual` (poppler) in a thread of
//! its own; the page on screen is shown at once from the sharpest rendering
//! there is while the exact one is made.

use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::manual::{Manual, PageRequest, Rendered};
use retrolaunch_core::Button;
use retrolaunch_theme::Color;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

pub struct Viewer {
    manual: Manual,
    rx: Receiver<Rendered>,
    page: u32,
}

/// Sizes are rounded up to this many pixels so small layout changes reuse a rendering.
const STEP: f32 = 16.0;

impl Viewer {
    /// Opens the PDF; `None` when poppler or the file is missing.
    pub fn open(path: &Path) -> Option<Self> {
        let mut manual = Manual::open(path)?;
        let (tx, rx) = channel();
        manual.start(move |r| {
            // The viewer may have been closed meanwhile.
            let _ = tx.send(r);
        });
        Some(Self { manual, rx, page: 1 })
    }

    /// Handles a button; `true` closes the viewer.
    pub fn press(&mut self, b: Button) -> bool {
        let last = self.manual.pages();
        let go = |page: u32, by: i64| (i64::from(page) + by).clamp(1, i64::from(last)) as u32;
        match b {
            Button::Left | Button::Up => self.page = go(self.page, -1),
            Button::Right | Button::Down => self.page = go(self.page, 1),
            Button::PageUp | Button::L2 => self.page = go(self.page, -10),
            Button::PageDown | Button::R2 => self.page = go(self.page, 10),
            Button::B | Button::A | Button::Start => return true,
            _ => {}
        }
        false
    }

    pub fn draw(&mut self, g: &mut Gfx, k: f32) {
        while let Ok(r) = self.rx.try_recv() {
            self.manual.store(r);
        }
        let (sw, sh) = g.size();
        let screen = Rect::new(0.0, 0.0, sw as f32, sh as f32);
        g.fill_rrect(screen, 0.0, Color::rgba(8, 10, 12, 255));
        let area = Rect::new(screen.x + 24.0 * k, screen.y + 20.0 * k, screen.w - 48.0 * k, screen.h - 80.0 * k);
        let (pw, ph) = self.manual.page_size(self.page);
        let scale = (area.w / pw).min(area.h / ph);
        let rect = Rect::from_center(area.center(), pw * scale, ph * scale);
        let round = |v: f32| ((v / STEP).ceil() * STEP).max(STEP) as u32;
        let wanted = PageRequest { page: self.page, width: round(rect.w), height: round(rect.h) };
        self.manual.want(wanted);
        let near: Vec<PageRequest> = [self.page + 1, self.page.saturating_sub(1)].into_iter().filter(|p| (1..=self.manual.pages()).contains(p)).map(|page| PageRequest { page, ..wanted }).collect();
        self.manual.ahead(&near);
        let shown = self.manual.get(&wanted).map(|i| (wanted, i)).or_else(|| self.manual.best(self.page));
        match shown {
            Some((req, image)) => g.pixels((u64::from(req.page) << 32) | u64::from(req.width), image.width, image.height, &image.pixels, rect),
            None => {
                g.text_anchored("Rendering…", FontId::Regular, 22.0 * k, Color::rgb(230, 234, 236), screen.center(), 0.5, 0.5);
            }
        }
        let label = format!("{} / {}", self.page, self.manual.pages());
        g.text_anchored(&label, FontId::Bold, 18.0 * k, Color::rgb(230, 234, 236), pt(screen.center().x, screen.bottom() - 34.0 * k), 0.5, 0.5);
        g.text_anchored("< >  Page      L2 R2  10 pages      B  Close", FontId::Regular, 13.0 * k, Color::rgba(230, 234, 236, 170), pt(screen.right() - 24.0 * k, screen.bottom() - 34.0 * k), 1.0, 0.5);
    }
}

//! Popups: the message box with buttons (EmulationStation's `GuiMsgBox`) and the
//! "starting a game" notice.

use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use crate::svg::Svg;
use retrolaunch_core::msgbox::{MsgBox, MsgIcon};
use retrolaunch_core::nav::{Effect, Hit};
use retrolaunch_theme::Color;

impl Ui {
    /// The picture of a message box: a coloured disc with a symbol.
    fn msg_icon(&mut self, g: &mut Gfx, icon: MsgIcon, center: crate::geom::Pt, size: f32) {
        let c = self.theme.colors.clone();
        let (tint, glyph) = match icon {
            MsgIcon::Info => (c.tile_palette.get(4).copied().unwrap_or(c.accent), "i"),
            MsgIcon::Question => (c.accent, "?"),
            MsgIcon::Error => (Color::rgb(214, 69, 65), "!"),
        };
        if icon == MsgIcon::Info {
            g.svg(Svg::Info, Rect::from_center(center, size, size), tint);
            return;
        }
        g.fill_rrect(Rect::from_center(center, size, size), size / 2.0, tint);
        g.text_anchored(glyph, FontId::Bold, size * 0.62, Color::rgb(255, 255, 255), center, 0.5, 0.5);
    }

    pub(super) fn msgbox(&mut self, g: &mut Gfx, screen: Rect, b: &MsgBox<Effect>) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 140));
        let lines: Vec<&str> = b.text.split('\n').collect();
        let text_h = lines.len().max(1) as f32 * 30.0 * k;
        let h = (70.0 * k + text_h + 100.0 * k).max(230.0 * k);
        let panel = Rect::from_center(screen.center(), (640.0 * k).min(screen.w - 40.0 * k), h.min(screen.h - 30.0 * k));
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        let icon = 54.0 * k;
        self.msg_icon(g, b.icon, pt(panel.x + 24.0 * k + icon / 2.0, panel.y + 24.0 * k + icon / 2.0), icon);
        let tx = panel.x + 24.0 * k + icon + 20.0 * k;
        let mut y = panel.y + 28.0 * k;
        for line in lines {
            g.text_fit(line, FontId::Bold, 19.0 * k, c.text, Rect::new(tx, y, panel.right() - tx - 24.0 * k, 28.0 * k), 0.0);
            y += 30.0 * k;
        }
        let n = b.buttons.len().max(1) as f32;
        let bw = ((panel.w - 48.0 * k - (n - 1.0) * 12.0 * k) / n).min(190.0 * k);
        let total = n * bw + (n - 1.0) * 12.0 * k;
        let mut x = panel.center().x - total / 2.0;
        for (i, btn) in b.buttons.iter().enumerate() {
            let r = Rect::new(x, panel.bottom() - 66.0 * k, bw, 44.0 * k);
            x += bw + 12.0 * k;
            let sel = i == b.cursor;
            g.fill_rrect(r, r.h / 2.0, if sel { c.accent } else { c.text_dim.with_alpha_mul(0.18) });
            g.text_fit(&btn.label, FontId::Bold, 17.0 * k, if sel { c.accent_text } else { c.text }, r.shrink_xy(10.0 * k, 0.0), 0.5);
            self.hits.push((r, Hit::MsgButton(i)));
        }
    }

    /// Shown while a game starts; it has no buttons, as input is locked meanwhile.
    pub(super) fn launch_dialog(&mut self, g: &mut Gfx, screen: Rect, name: &str) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 150));
        let panel = Rect::from_center(screen.center(), (560.0 * k).min(screen.w - 40.0 * k), 170.0 * k);
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        g.text_anchored("LAUNCHING GAME", FontId::Bold, 15.0 * k, c.text_dim, pt(panel.center().x, panel.y + 34.0 * k), 0.5, 0.5);
        g.text_fit(name, FontId::Bold, 24.0 * k, c.text, Rect::new(panel.x + 24.0 * k, panel.y + 56.0 * k, panel.w - 48.0 * k, 40.0 * k), 0.5);
        // A bar sliding back and forth: the launch has no measurable progress.
        let track = Rect::new(panel.x + 40.0 * k, panel.bottom() - 42.0 * k, panel.w - 80.0 * k, 6.0 * k);
        g.fill_rrect(track, track.h / 2.0, c.text_dim.with_alpha_mul(0.2));
        let phase = (self.time * 1.2).fract();
        let bar_w = track.w * 0.3;
        let x = track.x + (track.w - bar_w) * (1.0 - (phase * 2.0 - 1.0).abs());
        g.fill_rrect(Rect::new(x, track.y, bar_w, track.h), track.h / 2.0, c.accent);
    }
}

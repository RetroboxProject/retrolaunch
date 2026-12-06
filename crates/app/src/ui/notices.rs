//! The notification stack: pills above the help strip, newest at the bottom.

use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use crate::svg::Svg;
use retrolaunch_core::notify::{Level, Notice, Topic};
use retrolaunch_theme::Color;

impl Ui {
    pub(super) fn notices(&mut self, g: &mut Gfx, screen: Rect, help_bar: Rect, list: &[Notice]) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let mut bottom = help_bar.y - 10.0 * k;
        for n in list.iter().rev() {
            let has_detail = n.detail.is_some();
            let h = if has_detail { 58.0 * k } else { 42.0 * k };
            let tw = g.text_width(&n.text, FontId::Regular, 17.0 * k).min(screen.w * 0.7).max(160.0 * k);
            let w = tw + 40.0 * k + 36.0 * k;
            let r = Rect::new(screen.center().x - w / 2.0, bottom - h, w, h);
            g.shadow(r, h / 2.0, 14.0 * k, 4.0 * k, Color::rgba(0, 0, 0, 90));
            g.fill_rrect(r, h / 2.0, Color::rgba(20, 24, 28, 238));
            let tint = match n.level {
                Level::Info => c.accent,
                Level::Success => Color::rgb(76, 175, 120),
                Level::Warning => Color::rgb(230, 170, 60),
                Level::Error => Color::rgb(226, 82, 76),
            };
            let icon = match (n.topic, n.level) {
                (_, Level::Error) => Svg::Close,
                (_, Level::Success) => Svg::Check,
                (Topic::Download, _) => Svg::Download,
                (Topic::Music, _) => Svg::Play,
                _ => Svg::Info,
            };
            g.svg(icon, Rect::from_center(pt(r.x + 24.0 * k, r.center().y), 22.0 * k, 22.0 * k), tint);
            let text = Rect::new(r.x + 44.0 * k, r.y, r.w - 64.0 * k, if has_detail { h * 0.55 } else { h });
            g.text_fit(&n.text, FontId::Regular, 17.0 * k, Color::rgb(255, 255, 255), text, 0.0);
            if let Some(d) = &n.detail {
                g.text_fit(d, FontId::Regular, 13.0 * k, Color::rgba(255, 255, 255, 170), Rect::new(text.x, r.y + h * 0.5, text.w, h * 0.4), 0.0);
            }
            if let Some(p) = n.progress {
                let bar = Rect::new(r.x + 24.0 * k, r.bottom() - 8.0 * k, r.w - 48.0 * k, 3.0 * k);
                g.fill_rrect(bar, bar.h / 2.0, Color::rgba(255, 255, 255, 50));
                g.fill_rrect(Rect::new(bar.x, bar.y, bar.w * p, bar.h), bar.h / 2.0, tint);
            }
            bottom = r.y - 8.0 * k;
        }
    }
}

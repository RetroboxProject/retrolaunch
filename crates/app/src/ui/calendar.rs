//! The date picker over the metadata page.

use super::{Footer, Ui};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::calendar::{Calendar, Mode, WEEKDAYS};
use retrolaunch_core::nav::Hit;
use retrolaunch_theme::Color;

impl Ui {
    pub(super) fn calendar_dialog(&mut self, g: &mut Gfx, screen: Rect, title: &str, cal: &Calendar) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        let day = cal.mode == Mode::Day;
        let (cols, rows) = if day { (7, 6) } else { (4, 3) };
        let cell = Rect::new(0.0, 0.0, if day { 58.0 } else { 112.0 } * k, if day { 46.0 } else { 66.0 } * k);
        let gap = 6.0 * k;
        let grid_w = cols as f32 * cell.w + (cols - 1) as f32 * gap;
        let head = 120.0 * k + if day { 30.0 * k } else { 0.0 };
        let h = head + rows as f32 * (cell.h + gap) + 20.0 * k;
        let w = grid_w + 56.0 * k;
        let area = Rect::new(screen.x, screen.y, screen.w, screen.h - super::card::FOOTER_H * k);
        let panel = Rect::from_center(area.center(), w, h);
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        g.text_anchored(title, FontId::Bold, 17.0 * k, c.text_dim, pt(panel.center().x, panel.y + 28.0 * k), 0.5, 0.5);
        // Heading: arrows page, the title zooms out.
        let bar = Rect::new(panel.x + 28.0 * k, panel.y + 52.0 * k, grid_w, 44.0 * k);
        for (dir, x) in [(false, bar.x), (true, bar.right() - 44.0 * k)] {
            let r = Rect::new(x, bar.y, 44.0 * k, bar.h);
            g.fill_rrect(r, r.h / 2.0, c.text_dim.with_alpha_mul(0.14));
            g.icon(if dir { Icon::ChevronRight } else { Icon::ChevronLeft }, Rect::from_center(r.center(), 20.0 * k, 20.0 * k), c.text);
            self.hits.push((r, Hit::CalNav(Some(dir))));
        }
        let mid = Rect::new(bar.x + 52.0 * k, bar.y, bar.w - 104.0 * k, bar.h);
        g.fill_rrect(mid, mid.h / 2.0, c.text_dim.with_alpha_mul(0.14));
        g.text_fit(&cal.title(), FontId::Bold, 20.0 * k, c.text, mid.shrink_xy(10.0 * k, 0.0), 0.5);
        self.hits.push((mid, Hit::CalNav(None)));
        let mut y = panel.y + 108.0 * k;
        if day {
            for (i, wd) in WEEKDAYS.iter().enumerate() {
                let x = bar.x + i as f32 * (cell.w + gap);
                g.text_anchored(wd, FontId::Bold, 14.0 * k, c.text_dim, pt(x + cell.w / 2.0, y + 10.0 * k), 0.5, 0.5);
            }
            y += 30.0 * k;
        }
        let cursor = cal.cursor();
        for (i, (label, date)) in cal.cells().iter().enumerate() {
            let r = Rect::new(bar.x + (i % cols) as f32 * (cell.w + gap), y + (i / cols) as f32 * (cell.h + gap), cell.w, cell.h);
            let sel = i == cursor;
            if sel {
                g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
            } else if *date == cal.today() && day {
                g.stroke_rrect(r, self.theme.metrics.radius_row * k, 2.0 * k, c.accent);
            }
            // Days of the neighbouring months only fill the weeks.
            let dim = day && date.month != cal.date.month;
            let fg = if sel { c.accent_text } else if dim { c.text_dim.with_alpha_mul(0.5) } else { c.text };
            g.text_anchored(label, FontId::Bold, if day { 18.0 } else { 20.0 } * k, fg, r.center(), 0.5, 0.5);
            self.hits.push((r, Hit::CalCell(i)));
        }
        self.footer(g, panel, &[("Cancel", Footer::Back), ("Select", Footer::Accept)]);
    }
}

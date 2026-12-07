//! The menu opened by holding A on a game: EmulationStation's side panel, full
//! height on the right, with a title, group headings and the entries.

use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use crate::svg::Svg;
use retrolaunch_core::gamemenu::{GameAction, Row};
use retrolaunch_core::nav::{Footer, Hit, Model};
use retrolaunch_theme::Color;

fn icon_of(a: &GameAction) -> Svg {
    match a {
        GameAction::ViewManual | GameAction::ViewMagazine => Svg::BookOpen,
        GameAction::ViewMap => Svg::Globe,
        GameAction::ViewMedia => Svg::Image,
        GameAction::ViewVideo => Svg::Play,
        GameAction::Launch => Svg::Disc,
        GameAction::FindSimilar => Svg::Search,
        GameAction::DeleteGame => Svg::Delete,
        GameAction::ToggleFavorite => Svg::Star,
        GameAction::ToggleCollection(_) | GameAction::AddToCustom => Svg::Save,
        GameAction::Scrape => Svg::Camera,
        GameAction::Advanced => Svg::Settings,
        GameAction::EditMetadata => Svg::Edit,
    }
}

impl Ui {
    pub(super) fn game_menu(&mut self, g: &mut Gfx, screen: Rect, model: &Model) {
        let Some(menu) = &model.game_menu else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 150));
        let w = (screen.w * 0.34).clamp(340.0 * k, 560.0 * k).min(screen.w);
        let panel = Rect::new(screen.right() - w, screen.y, w, screen.h);
        g.fill_rrect(panel, 0.0, Color { a: 255, ..c.surface });
        self.hits.push((panel, Hit::Panel));
        let head = Rect::new(panel.x + 20.0 * k, panel.y + 14.0 * k, panel.w - 40.0 * k, 44.0 * k);
        g.text_fit(&menu.title, FontId::Bold, 22.0 * k, c.text, head, 0.5);
        g.line(pt(panel.x, head.bottom() + 8.0 * k), pt(panel.right(), head.bottom() + 8.0 * k), 1.0 * k, c.text_dim.with_alpha_mul(0.35));

        // Row positions, then scroll so the highlighted entry stays on screen.
        let (head_h, entry_h) = (46.0 * k, 40.0 * k);
        let mut y = 0.0;
        let mut placed = Vec::with_capacity(menu.rows.len());
        let mut entry_no = 0;
        for row in &menu.rows {
            match row {
                Row::Header(_) => {
                    placed.push((y, head_h, None));
                    y += head_h;
                }
                Row::Entry(_) => {
                    placed.push((y, entry_h, Some(entry_no)));
                    entry_no += 1;
                    y += entry_h;
                }
            }
        }
        let back = Rect::new(panel.x + 20.0 * k, panel.bottom() - 58.0 * k, panel.w - 40.0 * k, 40.0 * k);
        g.fill_rrect(back, back.h / 2.0, c.text_dim.with_alpha_mul(0.18));
        g.text_fit("Back", FontId::Bold, 17.0 * k, c.text, back.shrink_xy(10.0 * k, 0.0), 0.5);
        self.hits.push((back, Hit::Footer(Footer::Back)));
        let area = Rect::new(panel.x, head.bottom() + 16.0 * k, panel.w, panel.bottom() - head.bottom() - 82.0 * k);
        self.inset(g, area);
        let sel_bottom = placed.iter().find(|(_, _, n)| *n == Some(menu.cursor)).map_or(0.0, |(y, h, _)| y + h);
        let offset = (sel_bottom - area.h).max(0.0);
        g.clip(Some(area));
        for (row, (ry, rh, n)) in menu.rows.iter().zip(placed) {
            let rect = Rect::new(area.x + 8.0 * k, area.y + ry - offset, area.w - 16.0 * k, rh);
            if rect.bottom() < area.y || rect.y > area.bottom() {
                continue;
            }
            match row {
                Row::Header(h) => {
                    // Same look as the section titles of the Start menu.
                    g.text_anchored(h, FontId::Bold, 14.0 * k, c.text_dim, pt(rect.x + 12.0 * k, rect.y + rect.h * 0.62), 0.0, 0.5);
                }
                Row::Entry(e) => {
                    let selected = n == Some(menu.cursor);
                    let r = rect.shrink_xy(0.0, 2.0 * k);
                    if selected {
                        g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
                    }
                    let fg = if selected { c.accent_text } else { c.text };
                    let mut text_x = r.x + 14.0 * k;
                    g.svg(icon_of(&e.action), Rect::from_center(pt(text_x + 10.0 * k, r.center().y), 22.0 * k, 22.0 * k), fg);
                    text_x += 34.0 * k;
                    let label = g.ellipsize(&e.label, FontId::Regular, 17.0 * k, r.right() - text_x - 14.0 * k);
                    g.text_anchored(&label, FontId::Regular, 17.0 * k, fg, pt(text_x, r.center().y), 0.0, 0.5);
                    if let Some(n) = n {
                        self.hits.push((r.intersect(&area), Hit::GameEntry(n)));
                    }
                }
            }
        }
        g.clip(None);
        self.scrollbar(g, Rect::new(panel.right() - 9.0 * k, area.y + 2.0 * k, 4.0 * k, area.h - 4.0 * k), y, area.h, offset, c.text_dim);
    }
}

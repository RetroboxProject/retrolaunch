//! Network / Bluetooth / audio / display pages and their dialogs (on-screen
//! keyboard, confirmations, video-mode trial). Drawn on top of everything,
//! in the same card style as the menus.

use super::card::{icon_for, CardSpec, Top, CARD_H};
use super::frame::GroupSpec;
use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{Footer, Hit};
use retrolaunch_core::settings::{text, Body, CardPage, ControlKind, Dialog, Row, RowKind, Screen};
use retrolaunch_core::vkeyboard::{Key, Keyboard, Layer};
use retrolaunch_theme::Color;

impl Ui {
    pub(super) fn settings_screen(&mut self, g: &mut Gfx, screen: Rect, s: &Screen) {
        let (k, c) = (self.k, self.theme.colors.clone());
        if let Body::Cards(page) = s.body() {
            self.card_page(g, screen, s, &page);
            self.settings_dialogs(g, screen, s);
            return;
        }
        self.dim(g, screen);
        let rows = s.rows();
        let row_h = 48.0 * k;
        let max_rows = (((screen.h * super::frame::MAX_SCREEN_FRACTION - 160.0 * k) / row_h).floor() as usize).clamp(3, 10);
        let shown = rows.len().min(max_rows).max(1);
        let w = (680.0 * k).min(screen.w - 40.0 * k);
        // Modal buttons: Cancel/Back, and Apply on the display page (none while a dialog is open).
        self.footer_labels = match (s.dialog.is_some(), s.page() == Some(retrolaunch_core::settings::Page::Display)) {
            (true, _) => vec![],
            (false, true) => vec![("Cancel", Footer::Back), (text::APPLY, Footer::Accept)],
            (false, false) => vec![("Back", Footer::Back)],
        };
        let spec = [GroupSpec { heading: false, body: row_h * shown as f32 }];
        let panel = self.modal_panel(g, screen, w, self.frame_h(self.stack_height(&spec)), s.title(), "");
        let well = self.single_group(g, panel, None);
        if let Some(b) = s.busy() {
            g.text_anchored(b, FontId::Regular, 14.0 * k, c.text_dim, pt(panel.right() - 22.0 * k, panel.y + 34.0 * k), 1.0, 0.5);
        }
        let cursor = s.cursor().min(rows.len().saturating_sub(1));
        let first = cursor.saturating_sub(shown / 2).min(rows.len().saturating_sub(shown));
        if rows.is_empty() {
            let msg = if s.busy().is_some() { text::LOADING } else { text::NONE };
            g.text_anchored(msg, FontId::Regular, 18.0 * k, c.text_dim, pt(well.center().x, well.y + row_h * 0.5 + 4.0 * k), 0.5, 0.5);
        }
        for (n, row) in rows.iter().enumerate().skip(first).take(shown) {
            let rect = Rect::new(well.x + 6.0 * k, well.y + 4.0 * k + (n - first) as f32 * row_h, well.w - 12.0 * k, row_h - 4.0 * k);
            self.setting_row(g, rect, row, n == cursor && self.footer_focus.is_none());
            self.hits.push((rect, Hit::Setting(n)));
        }
        let viewport = self.viewport(panel);
        self.viewport_bar(g, viewport, rows.len() as f32 * row_h, first as f32 * row_h);
        self.settings_dialogs(g, screen, s);
    }

    fn settings_dialogs(&mut self, g: &mut Gfx, screen: Rect, s: &Screen) {
        match &s.dialog {
            Some(Dialog::Keyboard { purpose, keyboard }) => {
                let retrolaunch_core::settings::KeyPurpose::WifiPassword { ssid } = purpose;
                self.keyboard_dialog(g, screen, &format!("{} {ssid}", text::ENTER_PASSWORD), keyboard);
            }
            Some(Dialog::Confirm { question, subject, .. }) => self.message_dialog(g, screen, question, subject),
            Some(Dialog::Trial { remaining, .. }) => {
                let left = format!("Reverting in {} s", remaining.max(0.0).ceil() as u32);
                self.message_dialog(g, screen, text::KEEP_RESOLUTION, &left);
            }
            None => {}
        }
    }

    /// Audio / Bluetooth / Network: a row of cards with contextual controls under it.
    fn card_page(&mut self, g: &mut Gfx, screen: Rect, s: &Screen, page: &CardPage) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let ctrl_h = 50.0 * k;
        self.dim(g, screen);
        // The cards are a group of their own, the controls under them another: a submenu each, titled or not.
        let mut specs = vec![GroupSpec { heading: false, body: CARD_H * k + 26.0 * k }];
        if !page.controls.is_empty() {
            specs.push(GroupSpec { heading: false, body: ctrl_h * page.controls.len() as f32 });
        }
        let h = self.frame_h(self.stack_height(&specs));
        let cards_w = (page.cards.len().clamp(2, 3) as f32) * 216.0 * k + 64.0 * k;
        let subtitle = s.busy().filter(|b| b != &text::LOADING).map_or(page.subtitle.as_str(), |b| b);
        let panel = self.modal_panel(g, screen, cards_w.max(640.0 * k), h, s.title(), subtitle);
        let placed = self.stack_place(self.viewport(panel), &specs, 0.0);
        for p in &placed {
            self.group_frame(g, p, None);
        }
        let area = Rect::new(placed[0].well.x + 8.0 * k, placed[0].well.y + 4.0 * k, placed[0].well.w - 16.0 * k, CARD_H * k + 18.0 * k);
        if page.cards.is_empty() {
            let msg = page.empty.as_deref().unwrap_or(text::NONE);
            g.text_anchored(msg, FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        let on_cards = page.control.is_none();
        for (i, r) in self.card_row(g, area, page.cards.len(), page.cursor) {
            let card = &page.cards[i];
            let mut spec = CardSpec::new(icon_for(card.icon), &card.name);
            spec.label = &card.label;
            spec.value = card.value.as_deref();
            spec.lines = &card.lines;
            if let Some((t, tone)) = &card.badge {
                spec.top = Top::Badge(t, *tone);
            }
            spec.dim = card.dim;
            spec.focused = i == page.cursor;
            spec.soft = !on_cards || self.footer_focus.is_some();
            self.draw_card(g, r, &spec);
            self.hits.push((r, Hit::Card(i)));
        }
        if let Some(well) = placed.get(1).map(|p| p.well) {
            for (i, ctrl) in page.controls.iter().enumerate() {
                let row = Row {
                    label: ctrl.label.clone(),
                    value: Some(ctrl.value.clone()),
                    kind: match ctrl.kind {
                        ControlKind::Choice => RowKind::Choice,
                        ControlKind::Slider(p) => RowKind::Slider(p),
                        ControlKind::Toggle(on) => RowKind::Toggle(on),
                    },
                };
                let rect = Rect::new(well.x + 6.0 * k, well.y + 4.0 * k + i as f32 * ctrl_h, well.w - 12.0 * k, ctrl_h - 4.0 * k);
                self.setting_row(g, rect, &row, page.control == Some(i) && self.footer_focus.is_none());
                self.hits.push((rect, Hit::Control(i)));
            }
        }
    }

    fn setting_row(&mut self, g: &mut Gfx, rect: Rect, row: &Row, selected: bool) {
        let (k, c) = (self.k, self.theme.colors.clone());
        if selected {
            g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
        }
        let (fg, dim): (Color, Color) = if selected { (c.accent_text, c.accent_text.with_alpha_mul(0.85)) } else { (c.text, c.text_dim) };
        let (left, right) = (rect.x + 18.0 * k, rect.right() - 18.0 * k);
        let mid = rect.center().y;
        let mut label_x = left;
        if let RowKind::Device { gamepad, connected, .. } = &row.kind {
            let tint = if *connected { fg } else { dim };
            let at = pt(left + 11.0 * k, mid);
            if *gamepad {
                g.icon(Icon::Gamepad, Rect::from_center(at, 22.0 * k, 22.0 * k), tint);
            } else {
                // No icon for other device kinds: a dot, filled when connected.
                g.circle(at, 5.0 * k, tint);
            }
            label_x += 34.0 * k;
        }
        // Right-hand control; returns the x where the label must stop.
        let mut limit = right;
        match &row.kind {
            RowKind::Info => {
                if let Some(v) = &row.value {
                    let w = g.text_width(v, FontId::Bold, 17.0 * k);
                    g.text_anchored(v, FontId::Bold, 17.0 * k, dim, pt(right, mid), 1.0, 0.5);
                    limit = right - w - 16.0 * k;
                }
            }
            RowKind::Action => {
                g.icon(Icon::ChevronRight, Rect::from_center(pt(right - 8.0 * k, mid), 16.0 * k, 16.0 * k), dim);
                limit = right - 28.0 * k;
            }
            RowKind::Toggle(on) => {
                let sw = Rect::from_center(pt(right - 26.0 * k, mid), 52.0 * k, 28.0 * k);
                let track = if *on { if selected { c.accent_text } else { c.accent } } else { dim.with_alpha_mul(0.45) };
                g.fill_rrect(sw, sw.h / 2.0, track);
                let knob_x = if *on { sw.right() - 14.0 * k } else { sw.x + 14.0 * k };
                let knob = if selected { c.accent } else { c.surface };
                g.circle(pt(knob_x, mid), 10.0 * k, knob);
                limit = sw.x - 16.0 * k;
            }
            RowKind::Slider(p) => {
                let bar = Rect::new(right - 230.0 * k, mid - 4.0 * k, 160.0 * k, 8.0 * k);
                g.fill_rrect(bar, 4.0 * k, dim.with_alpha_mul(0.35));
                g.fill_rrect(Rect::new(bar.x, bar.y, bar.w * f32::from(*p).min(100.0) / 100.0, bar.h), 4.0 * k, fg);
                if let Some(v) = &row.value {
                    g.text_anchored(v, FontId::Bold, 16.0 * k, fg, pt(right, mid), 1.0, 0.5);
                }
                limit = bar.x - 16.0 * k;
            }
            RowKind::Choice => {
                if let Some(v) = &row.value {
                    let maxw = (right - left) * 0.55;
                    let v = g.ellipsize(v, FontId::Bold, 17.0 * k, maxw);
                    let vw = g.text_width(&v, FontId::Bold, 17.0 * k);
                    g.icon(Icon::ChevronRight, Rect::from_center(pt(right - 7.0 * k, mid), 16.0 * k, 16.0 * k), dim);
                    g.text_anchored(&v, FontId::Bold, 17.0 * k, fg, pt(right - 20.0 * k, mid), 1.0, 0.5);
                    g.icon(Icon::ChevronLeft, Rect::from_center(pt(right - 20.0 * k - vw - 12.0 * k, mid), 16.0 * k, 16.0 * k), dim);
                    limit = right - 20.0 * k - vw - 34.0 * k;
                }
            }
            RowKind::Wifi { signal, secure, active, saved } => {
                let mut x = right;
                // Signal bars, left to right growing.
                let lit = (usize::from(*signal) * 4).div_ceil(100).clamp(1, 4);
                for i in (0..4).rev() {
                    let h = (6.0 + 5.0 * i as f32) * k;
                    let bar = Rect::new(x - 5.0 * k, mid + 10.0 * k - h, 5.0 * k, h);
                    g.fill_rrect(bar, 1.5 * k, if i < lit { fg } else { dim.with_alpha_mul(0.35) });
                    x -= 8.0 * k;
                }
                x -= 10.0 * k;
                if *secure {
                    let body = Rect::from_center(pt(x - 7.0 * k, mid + 3.0 * k), 14.0 * k, 11.0 * k);
                    g.fill_rrect(body, 2.0 * k, dim);
                    g.stroke_rrect(Rect::from_center(pt(body.center().x, body.y - 1.0 * k), 8.0 * k, 10.0 * k), 4.0 * k, 1.8 * k, dim);
                    x -= 26.0 * k;
                }
                let tag = if *active { Some(text::CONNECTED) } else if *saved { Some("Saved") } else { None };
                if let Some(t) = tag {
                    let tw = g.text_width(t, FontId::Regular, 14.0 * k);
                    g.text_anchored(t, FontId::Regular, 14.0 * k, dim, pt(x, mid), 1.0, 0.5);
                    x -= tw + 12.0 * k;
                }
                limit = x - 8.0 * k;
            }
            RowKind::Device { .. } => {
                if let Some(v) = &row.value {
                    let w = g.text_width(v, FontId::Regular, 15.0 * k);
                    g.text_anchored(v, FontId::Regular, 15.0 * k, dim, pt(right, mid), 1.0, 0.5);
                    limit = right - w - 16.0 * k;
                }
            }
        }
        let info_like = matches!(row.kind, RowKind::Info) && row.value.is_none();
        let fg_label = if info_like { dim } else { fg };
        g.text_fit(&row.label, FontId::Regular, 19.0 * k, fg_label, Rect::new(label_x, rect.y, (limit - label_x).max(40.0 * k), rect.h), 0.0);
    }

    fn message_dialog(&mut self, g: &mut Gfx, screen: Rect, title: &str, body: &str) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 120));
        let panel = Rect::from_center(screen.center(), (520.0 * k).min(screen.w - 40.0 * k), 170.0 * k);
        self.panel(g, panel, self.theme.metrics.radius_card * k, opaque(c.surface));
        g.text_anchored(title, FontId::Bold, 21.0 * k, c.text, pt(panel.center().x, panel.y + 42.0 * k), 0.5, 0.5);
        g.text_fit(body, FontId::Regular, 18.0 * k, c.text_dim, Rect::new(panel.x + 24.0 * k, panel.y + 66.0 * k, panel.w - 48.0 * k, 40.0 * k), 0.5);
    }

    pub(super) fn keyboard_dialog(&mut self, g: &mut Gfx, screen: Rect, title: &str, kb: &Keyboard) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 120));
        let rows = kb.rows();
        let key_h = 46.0 * k;
        let gap = 6.0 * k;
        let w = (760.0 * k).min(screen.w - 30.0 * k);
        // The text field grows downwards with what is typed, up to 86% of the screen's height.
        let shown = kb.shown();
        let (px, lh) = (22.0 * k, g.line_height(FontId::Regular, 22.0 * k));
        let lines = wrap_lines(g, &shown, px, w - 48.0 * k - 32.0 * k);
        let rest = 102.0 * k + rows.len() as f32 * (key_h + gap) + 30.0 * k;
        let max_total = (screen.h * 0.86).min(screen.h - 20.0 * k);
        let field_h = (lines.len() as f32 * lh + 20.0 * k).max(48.0 * k).min((max_total - rest).max(48.0 * k));
        let h = rest + field_h;
        let panel = Rect::from_center(screen.center(), w, h.min(screen.h - 20.0 * k));
        self.panel(g, panel, self.theme.metrics.radius_card * k, opaque(c.surface));
        g.text_anchored(title, FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 32.0 * k), 0.5, 0.5);
        let field = Rect::new(panel.x + 24.0 * k, panel.y + 54.0 * k, panel.w - 48.0 * k, field_h);
        g.fill_rrect(field, 12.0 * k, c.text_dim.with_alpha_mul(0.14));
        let visible = (((field_h - 20.0 * k) / lh).floor() as usize).max(1);
        let first = lines.len().saturating_sub(visible);
        let text_x = field.x + 16.0 * k;
        let mut y = field.y + 10.0 * k;
        for line in &lines[first..] {
            g.text(line, FontId::Regular, px, c.text, text_x, y);
            y += lh;
        }
        let last = lines.last().map_or("", String::as_str);
        let caret_x = text_x + g.text_width(last, FontId::Regular, px) + 2.0 * k;
        let caret_y = y - lh;
        if ((self.time * 2.0) as u32).is_multiple_of(2) {
            g.line(pt(caret_x, caret_y + 2.0 * k), pt(caret_x, caret_y + lh - 2.0 * k), 2.0 * k, c.accent);
        }
        let grid = Rect::new(panel.x + 24.0 * k, field.bottom() + 18.0 * k, panel.w - 48.0 * k, rows.len() as f32 * (key_h + gap));
        for (r, keys) in rows.iter().enumerate() {
            let widths: Vec<f32> = if r + 1 == rows.len() { vec![2.0, 2.0, 3.0, 1.5, 1.5] } else { vec![1.0; keys.len()] };
            let total: f32 = widths.iter().sum();
            let unit = (grid.w - gap * (keys.len() as f32 - 1.0)) / total;
            let mut x = grid.x;
            for (col, (key, wu)) in keys.iter().zip(&widths).enumerate() {
                let kw = unit * wu;
                let rect = Rect::new(x, grid.y + r as f32 * (key_h + gap), kw, key_h);
                x += kw + gap;
                let sel = kb.row == r && kb.col == col;
                let active = (*key == Key::Shift && kb.layer == Layer::Upper) || (*key == Key::Symbols && kb.layer == Layer::Symbols);
                let fill = if sel { c.accent } else if active { c.accent.with_alpha_mul(0.35) } else { c.text_dim.with_alpha_mul(0.16) };
                g.fill_rrect(rect, 10.0 * k, fill);
                let label = match key {
                    Key::Char(ch) => ch.to_string(),
                    Key::Shift => "Shift".to_string(),
                    Key::Symbols => (if kb.layer == Layer::Symbols { "abc" } else { "#+=" }).to_string(),
                    Key::Space => "Space".to_string(),
                    Key::Backspace => "Delete".to_string(),
                    Key::Done => "OK".to_string(),
                };
                let fg = if sel { c.accent_text } else { c.text };
                g.text_anchored(&label, FontId::Bold, 19.0 * k, fg, rect.center(), 0.5, 0.5);
                self.hits.push((rect, Hit::Key(r, col)));
            }
        }
    }
}

/// Breaks `text` into lines no wider than `max_w`, at spaces when it can and anywhere otherwise.
fn wrap_lines(g: &mut Gfx, text: &str, px: f32, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for ch in text.chars() {
        let mut next = line.clone();
        next.push(ch);
        if g.text_width(&next, FontId::Regular, px) <= max_w || line.is_empty() {
            line = next;
            continue;
        }
        // Move the unfinished word down with the character that did not fit.
        match line.rfind(' ') {
            Some(at) if ch != ' ' => {
                let tail = line.split_off(at + 1);
                lines.push(line);
                line = tail;
                line.push(ch);
            }
            _ => {
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    lines.push(line);
    lines
}

/// Same color without transparency, so what is behind a dialog never bleeds through.
fn opaque(c: Color) -> Color {
    Color { a: 255, ..c }
}

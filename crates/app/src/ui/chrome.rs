//! Top and bottom bars: pills with tabs, clock, dock and help.

use super::{lerp_to, Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{DockItem, Focus, Hit, MenuKind, Model, Tab};
use retrolaunch_core::ViewStyle;
use retrolaunch_core::status::Link;
use retrolaunch_theme::Color;

impl Ui {
    pub(super) fn top_bar(&mut self, g: &mut Gfx, bar: Rect, model: &Model, v: &View, dt: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        // Left pill: tabs.
        let tabs = [(Tab::Dashboard, "Dashboard", Icon::Dashboard), (Tab::Gaming, "Gaming", Icon::Gamepad)];
        let widths: Vec<f32> = tabs.iter().map(|t| g.text_width(t.1, FontId::Bold, 16.0 * k) + 62.0 * k).collect();
        let total: f32 = widths.iter().sum::<f32>() + 12.0 * k;
        let pill = Rect::new(bar.x, bar.y, total, bar.h);
        self.card(g, pill, bar.h / 2.0, c.surface);
        let mut x = pill.x + 6.0 * k;
        for ((tab, label, icon), w) in tabs.iter().zip(&widths) {
            let seg = Rect::new(x, pill.y + 5.0 * k, *w, pill.h - 10.0 * k);
            let active = model.tab == *tab;
            if active {
                g.fill_rrect(seg, seg.h / 2.0, c.accent);
            }
            let fg = if active { c.accent_text } else { c.text_dim };
            g.icon(*icon, Rect::from_center(pt(seg.x + 22.0 * k, seg.center().y), 20.0 * k, 20.0 * k), fg);
            g.text_anchored(label, FontId::Bold, 16.0 * k, fg, pt(seg.x + 40.0 * k, seg.center().y), 0.0, 0.5);
            self.hits.push((seg, Hit::Tab(*tab)));
            x += w;
        }

        // Right pill: one activity icon per player's gamepad, then the clock.
        // Each icon is dimmed, lights up while that pad is held, and changes
        // color while its HOTKEY is held (as in EmulationStation).
        let now = chrono::Local::now().format("%H:%M").to_string();
        let tw = g.text_width(&now, FontId::Bold, 18.0 * k);
        let n = v.pad_activity.len();
        self.pad_glow.resize(n, (0.0, 0.0));
        let (icon, gap) = (20.0 * k, 7.0 * k);
        let pads_w = if n == 0 { 0.0 } else { n as f32 * (icon + gap) + 8.0 * k };
        // System status: connectivity icon and the machine's battery.
        let batt_text = v.battery.map(|b| format!("{}%", b.percent));
        let batt_w = batt_text.as_ref().map_or(0.0, |t| 26.0 * k + 6.0 * k + g.text_width(t, FontId::Bold, 14.0 * k) + 14.0 * k);
        let link_w = if v.link.is_some() { icon + 12.0 * k } else { 0.0 };
        let w = tw + pads_w + link_w + batt_w + 36.0 * k;
        let pill = Rect::new(bar.right() - w, bar.y, w, bar.h);
        self.card(g, pill, bar.h / 2.0, c.surface);
        let mut x = pill.x + 18.0 * k;
        if let Some(link) = v.link {
            self.link_icon(g, Rect::from_center(pt(x + icon / 2.0, pill.center().y), icon, icon), link);
            x += icon + 12.0 * k;
        }
        if let (Some(b), Some(t)) = (v.battery, &batt_text) {
            let body = Rect::from_center(pt(x + 11.0 * k, pill.center().y), 22.0 * k, 12.0 * k);
            self.battery_glyph(g, body, b.percent as f32 / 100.0, b.charging, b.is_low());
            x += 26.0 * k + 6.0 * k;
            g.text_anchored(t, FontId::Bold, 14.0 * k, c.text, pt(x, pill.center().y), 0.0, 0.5);
            x += g.text_width(t, FontId::Bold, 14.0 * k) + 14.0 * k;
        }
        for (i, (held, hot)) in v.pad_activity.iter().enumerate() {
            let target = (if *held { 1.0 } else { 0.0 }, if *hot { 1.0 } else { 0.0 });
            let glow = &mut self.pad_glow[i];
            lerp_to(&mut glow.0, target.0, dt * 2.0);
            lerp_to(&mut glow.1, target.1, dt * 2.0);
            let idle = c.text_dim.with_alpha_mul(0.55);
            let lit = c.pad_active.lerp(c.pad_hotkey, glow.1);
            let color = idle.lerp(lit, glow.0.max(glow.1));
            let pad_y = if v.pad_charge.get(i).and_then(|l| l.fraction()).is_some() { pill.center().y - 3.0 * k } else { pill.center().y };
            g.icon(Icon::Gamepad, Rect::from_center(pt(x + icon / 2.0, pad_y), icon, icon), color);
            if let Some(level) = v.pad_charge.get(i).filter(|l| l.fraction().is_some()) {
                let bar = Rect::new(x + 1.0 * k, pad_y + icon / 2.0 + 2.0 * k, icon - 2.0 * k, 3.0 * k);
                self.charge_bar(g, bar, level.fraction().unwrap_or(0.0), level.is_low());
            }
            x += icon + gap;
        }
        x += if n == 0 { 0.0 } else { 8.0 * k };
        g.text_anchored(&now, FontId::Bold, 18.0 * k, c.text, pt(x, pill.center().y), 0.0, 0.5);
    }

    /// Connectivity glyph: wired, Wi-Fi, or either one struck through.
    fn link_icon(&self, g: &mut Gfx, r: Rect, link: Link) {
        let c = &self.theme.colors;
        let (icon, color) = match link {
            Link::Ethernet => (Icon::Ethernet, c.text),
            Link::Wifi => (Icon::Wifi, c.text),
            Link::NoInternet => (Icon::Wifi, c.text_dim.with_alpha_mul(0.7)),
            Link::Offline => (Icon::Wifi, c.text_dim.with_alpha_mul(0.45)),
        };
        g.icon(icon, r, color);
        if matches!(link, Link::Offline | Link::NoInternet) {
            let k = self.k;
            g.line(pt(r.x + 2.0 * k, r.bottom() - 2.0 * k), pt(r.right() - 2.0 * k, r.y + 2.0 * k), 2.2 * k, Color::rgb(214, 76, 70));
        }
    }

    /// Battery outline with a terminal nub and a fill that turns red when low.
    fn battery_glyph(&self, g: &mut Gfx, body: Rect, fraction: f32, charging: bool, low: bool) {
        let (k, c) = (self.k, &self.theme.colors);
        g.stroke_rrect(body, 3.0 * k, 1.6 * k, c.text_dim);
        g.fill_rrect(Rect::new(body.right() + 1.0 * k, body.center().y - 2.5 * k, 2.2 * k, 5.0 * k), 1.0 * k, c.text_dim);
        let fill = Rect::new(body.x + 2.5 * k, body.y + 2.5 * k, ((body.w - 5.0 * k) * fraction.clamp(0.0, 1.0)).max(1.5 * k), body.h - 5.0 * k);
        let color = if low { Color::rgb(214, 76, 70) } else if charging { c.accent } else { c.text };
        g.fill_rrect(fill, 1.5 * k, color);
    }

    /// Thin gauge under a gamepad icon.
    fn charge_bar(&self, g: &mut Gfx, bar: Rect, fraction: f32, low: bool) {
        let (k, c) = (self.k, &self.theme.colors);
        g.fill_rrect(bar, 1.5 * k, c.text_dim.with_alpha_mul(0.3));
        let color = if low { Color::rgb(214, 76, 70) } else { c.pad_active };
        g.fill_rrect(Rect::new(bar.x, bar.y, bar.w * fraction.clamp(0.0, 1.0), bar.h), 1.5 * k, color);
    }

    /// Dock: large central pill (Switch style) with colored icons; the
    /// focused one is filled with the accent and named below.
    pub(super) fn dock(&mut self, g: &mut Gfx, area: Rect, model: &Model) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let items = [
            (DockItem::Apps, Icon::Apps),
            (DockItem::Menu, Icon::Gear),
            (DockItem::Power, Icon::Power),
        ];
        let palette = |i: usize| c.tile_palette[[4, 1, 7, 0][i % 4] % c.tile_palette.len()];
            let (slot, d) = (50.0 * k, 38.0 * k);
            let pill = Rect::from_center(area.center(), slot * items.len() as f32 + 16.0 * k, 52.0 * k);
            self.card(g, pill, pill.h / 2.0, c.surface);
            for (i, (item, icon)) in items.iter().enumerate() {
                let center = pt(pill.x + 8.0 * k + slot * (i as f32 + 0.5), pill.center().y);
                let focused = model.focus == Focus::Dock(i);
                let seg = Rect::from_center(center, slot, pill.h);
                if focused {
                    let r = Rect::from_center(center, d + 4.0 * k, d + 4.0 * k);
                    g.fill_rrect(r.expand(4.0 * k), r.w / 2.0 + 4.0 * k, c.accent.with_alpha_mul(0.28));
                    g.fill_rrect(r, r.w / 2.0, c.accent);
                    g.icon(*icon, Rect::from_center(center, 22.0 * k, 22.0 * k), c.accent_text);
                    g.text_anchored(item.label(), FontId::Bold, 17.0 * k, c.on_bg, pt(center.x, pill.y - 14.0 * k), 0.5, 0.5);
                } else {
                    g.icon(*icon, Rect::from_center(center, 22.0 * k, 22.0 * k), palette(i));
                }
                self.hits.push((seg, Hit::Dock(i)));
            }
    }

    /// Discreet button help: plain text on the background, bottom right.
    pub(super) fn help_bar(&mut self, g: &mut Gfx, bar: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let hints = help(model, v);
        let widths: Vec<(f32, f32)> = hints
            .iter()
            .map(|(b, l)| {
                let bw = g.text_width(b, FontId::Bold, 11.0 * k).max(11.0 * k) + 12.0 * k;
                (bw, g.text_width(l, FontId::Regular, 13.0 * k))
            })
            .collect();
        let total: f32 = widths.iter().map(|(bw, lw)| bw + 6.0 * k + lw + 20.0 * k).sum::<f32>() - 20.0 * k;
        let mut x = bar.right() - total;
        // Over a modal's dimmed backdrop the usual dim tone would vanish.
        let dim = if model.settings.is_some() || model.players.is_some() || model.apps.is_some() || model.features.is_some() || model.game_menu.is_some() { Color::rgba(245, 247, 248, 230) } else { c.on_bg_dim };
        for ((b, l), (bw, lw)) in hints.iter().zip(widths) {
            let badge = Rect::new(x, bar.center().y - 9.0 * k, bw, 18.0 * k);
            g.stroke_rrect(badge, 9.0 * k, 1.4 * k, dim.with_alpha_mul(0.8));
            g.text_anchored(b, FontId::Bold, 11.0 * k, dim, badge.center(), 0.5, 0.5);
            x += bw + 6.0 * k;
            g.text_anchored(l, FontId::Regular, 13.0 * k, dim, pt(x, bar.center().y), 0.0, 0.5);
            x += lw + 20.0 * k;
        }
    }
}

/// Help prompts by context (like ES's `HelpComponent`).
pub fn help(model: &Model, v: &View) -> Vec<(&'static str, &'static str)> {
    if model.msgbox.is_some() {
        return vec![("< >", "Select"), ("A", "Choose"), ("B", "Close")];
    }
    if model.prompt.is_some() {
        return vec![("A", "Type"), ("X", "Delete"), ("Y", "Space"), ("Select", "Shift"), ("Start", "OK"), ("B", "Cancel")];
    }
    if let Some(m) = &model.game_menu {
        return vec![("A", "Choose"), ("B", if m.parent.is_some() { "Back" } else { "Close" })];
    }
    if model.footer_focus.is_some() {
        return vec![("< >", "Choose"), ("A", "Press"), ("^", "Up")];
    }
    if let Some(f) = &model.features {
        if f.edit.is_some() {
            return vec![("A", "Type"), ("X", "Delete"), ("Y", "Space"), ("Start", "OK"), ("B", "Cancel")];
        }
        if f.calendar.is_some() {
            return vec![("D-pad", "Move"), ("A", "Zoom in"), ("Y", "Zoom out"), ("L1 R1", "Page"), ("Select", "Today"), ("X", "Clear"), ("Start", "Select"), ("B", "Cancel")];
        }
        if f.picker.is_some() {
            return vec![("A", "Choose"), ("B", "Cancel")];
        }
        if model.scraper.is_some() {
            return vec![("< >", "Change"), ("A", "Edit"), ("L1 R1", "Tab"), ("Start", "Scrape now"), ("B", "Back")];
        }
        if f.meta.is_some() {
            return vec![("< >", "Change"), ("A", "Edit"), ("X", "Clear"), ("Start", "Save"), ("B", "Back")];
        }
        return vec![("< >", "Change"), ("A", "Next"), ("X", "Default"), ("B", "Back")];
    }
    if let Some(s) = &model.settings {
        return s.hints();
    }
    if let Some(a) = &model.apps {
        if a.ask.is_some() {
            return vec![("A", "Close and open"), ("B", "Cancel")];
        }
        let other = if v.config.apps_view == retrolaunch_core::AppsStyle::Grid { "List" } else { "Grid" };
        return vec![("A", "Open"), ("X", other), ("B", "Back")];
    }
    if let Some(p) = &model.players {
        return if p.grabbed { vec![("D-pad", "Move"), ("A", "Drop"), ("B", "Drop")] } else { vec![("A", "Remap"), ("Y", "Move"), ("X", "Keyboard"), ("B", "Back")] };
    }
    if let Some(m) = model.menus.last() {
        let mut h = vec![("A", "Choose"), ("B", "Back")];
        if matches!(m.kind, MenuKind::Main) {
            h.push(("Start", "Close"));
        }
        return h;
    }
    if let Focus::Dock(_) = model.focus {
        return vec![("A", "Open"), ("B", "Back")];
    }
    match (model.tab, model.games.as_ref()) {
        (Tab::Dashboard, _) => vec![("A", "Open"), ("L1 R1", "Gaming"), ("Start", "Menu")],
        (Tab::Gaming, None) => vec![("A", "Enter"), ("X", "Random"), ("Select", "Sort"), ("B", "Dashboard"), ("Start", "Menu")],
        (Tab::Gaming, Some(gv)) => {
            let style = Model::view_style(v.config, &gv.system_id);
            // Held buttons are written as EmulationStation's help does: the long action second.
            let mut h = vec![("A", "Launch"), ("B", "Back"), ("Select", "Options"), ("Hold A", "Game menu"), ("Y", "Search"), ("Hold X", "Favorite"), ("Hold Y", "Random")];
            h.push(if style == ViewStyle::Grid { ("L1 R1", "System") } else { ("< >", "System") });
            h
        }
    }
}

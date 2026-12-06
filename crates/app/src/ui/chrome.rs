//! Top and bottom bars: pills with tabs, clock, dock and help.

use super::{lerp_to, Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{DockItem, Focus, Hit, MenuKind, Model, Tab};
use retrolaunch_core::ViewStyle;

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
        let w = tw + pads_w + 36.0 * k;
        let pill = Rect::new(bar.right() - w, bar.y, w, bar.h);
        self.card(g, pill, bar.h / 2.0, c.surface);
        let mut x = pill.x + 18.0 * k;
        for (i, (held, hot)) in v.pad_activity.iter().enumerate() {
            let target = (if *held { 1.0 } else { 0.0 }, if *hot { 1.0 } else { 0.0 });
            let glow = &mut self.pad_glow[i];
            lerp_to(&mut glow.0, target.0, dt * 2.0);
            lerp_to(&mut glow.1, target.1, dt * 2.0);
            let idle = c.text_dim.with_alpha_mul(0.55);
            let lit = c.pad_active.lerp(c.pad_hotkey, glow.1);
            let color = idle.lerp(lit, glow.0.max(glow.1));
            g.icon(Icon::Gamepad, Rect::from_center(pt(x + icon / 2.0, pill.center().y), icon, icon), color);
            x += icon + gap;
        }
        x += if n == 0 { 0.0 } else { 8.0 * k };
        g.text_anchored(&now, FontId::Bold, 18.0 * k, c.text, pt(x, pill.center().y), 0.0, 0.5);
    }

    pub(super) fn bottom_bar(&mut self, g: &mut Gfx, bar: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        // Dock: pill with icons; the focused one expands with its name.
        let items = [(DockItem::Apps, Icon::Apps), (DockItem::Settings, Icon::Gear), (DockItem::Power, Icon::Power)];
        let btn = bar.h - 10.0 * k;
        let mut widths = Vec::new();
        for (i, (item, _)) in items.iter().enumerate() {
            let focused = model.focus == Focus::Dock(i);
            widths.push(if focused { btn + g.text_width(item.label(), FontId::Bold, 15.0 * k) + 18.0 * k } else { btn });
        }
        let total = widths.iter().sum::<f32>() + 6.0 * k * (items.len() as f32 - 1.0) + 12.0 * k;
        let dock = Rect::new(bar.x, bar.y, total, bar.h);
        self.card(g, dock, bar.h / 2.0, c.surface);
        let mut x = dock.x + 6.0 * k;
        for (i, ((item, icon), w)) in items.iter().zip(&widths).enumerate() {
            let seg = Rect::new(x, dock.y + 5.0 * k, *w, btn);
            let focused = model.focus == Focus::Dock(i);
            if focused {
                g.fill_rrect(seg, seg.h / 2.0, c.accent);
            }
            let fg = if focused { c.accent_text } else { c.text_dim };
            g.icon(*icon, Rect::from_center(pt(seg.x + btn / 2.0, seg.center().y), 22.0 * k, 22.0 * k), fg);
            if focused {
                g.text_anchored(item.label(), FontId::Bold, 15.0 * k, fg, pt(seg.x + btn - 2.0 * k, seg.center().y), 0.0, 0.5);
            }
            self.hits.push((seg, Hit::Dock(i)));
            x += w + 6.0 * k;
        }

        // Contextual help, on the right (clipped on the right if it does not fit).
        let hints = help(model, v);
        let avail = bar.right() - dock.right() - 20.0 * k;
        let mut chosen: Vec<(&str, &str)> = Vec::new();
        let mut used = 24.0 * k;
        for (b, l) in &hints {
            let w = g.text_width(b, FontId::Bold, 12.0 * k).max(14.0 * k) + 14.0 * k + g.text_width(l, FontId::Regular, 14.0 * k) + 28.0 * k;
            if used + w > avail {
                break;
            }
            used += w;
            chosen.push((b, l));
        }
        if chosen.is_empty() {
            return;
        }
        let pill = Rect::new(bar.right() - used, bar.y + 3.0 * k, used, bar.h - 6.0 * k);
        self.card(g, pill, pill.h / 2.0, c.surface);
        let mut x = pill.x + 14.0 * k;
        for (b, l) in chosen {
            let bw = g.text_width(b, FontId::Bold, 12.0 * k).max(14.0 * k) + 14.0 * k;
            let badge = Rect::new(x, pill.center().y - 10.0 * k, bw, 20.0 * k);
            g.fill_rrect(badge, 10.0 * k, c.surface_alt);
            g.text_anchored(b, FontId::Bold, 12.0 * k, c.text, badge.center(), 0.5, 0.5);
            x += bw + 6.0 * k;
            let lw = g.text(l, FontId::Regular, 14.0 * k, c.text_dim, x, pill.center().y - g.line_height(FontId::Regular, 14.0 * k) / 2.0);
            x += lw + 22.0 * k;
        }
    }
}

/// Help prompts by context (like ES's `HelpComponent`).
pub fn help(model: &Model, v: &View) -> Vec<(&'static str, &'static str)> {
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
            let mut h = vec![("A", "Launch"), ("B", "Back"), ("Y", "Favorite"), ("X", "Random"), ("Select", "Options")];
            h.push(if style == ViewStyle::Grid { ("L1 R1", "System") } else { ("< >", "System") });
            h
        }
    }
}

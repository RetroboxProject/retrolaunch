//! Barras superior e inferior: píldoras con pestañas, reloj, dock y ayuda.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{DockItem, Focus, Hit, MenuKind, Model, Tab};
use retrolaunch_core::ViewStyle;

impl Ui {
    pub(super) fn top_bar(&mut self, g: &mut Gfx, bar: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        // Píldora izquierda: pestañas.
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

        // Píldora derecha: mando + reloj.
        let now = chrono::Local::now().format("%H:%M").to_string();
        let tw = g.text_width(&now, FontId::Bold, 18.0 * k);
        let pad_name = v.pad.map(|n| g.ellipsize(n, FontId::Regular, 13.0 * k, 190.0 * k));
        let pad_w = pad_name.as_ref().map_or(0.0, |n| g.text_width(n, FontId::Regular, 13.0 * k) + 34.0 * k);
        let w = tw + pad_w + 36.0 * k;
        let pill = Rect::new(bar.right() - w, bar.y, w, bar.h);
        self.card(g, pill, bar.h / 2.0, c.surface);
        let mut x = pill.x + 18.0 * k;
        if let Some(n) = pad_name {
            g.icon(Icon::Gamepad, Rect::from_center(pt(x + 9.0 * k, pill.center().y), 18.0 * k, 18.0 * k), c.text_dim);
            g.text_anchored(&n, FontId::Regular, 13.0 * k, c.text_dim, pt(x + 26.0 * k, pill.center().y), 0.0, 0.5);
            x += pad_w;
        }
        g.text_anchored(&now, FontId::Bold, 18.0 * k, c.text, pt(x, pill.center().y), 0.0, 0.5);
    }

    pub(super) fn bottom_bar(&mut self, g: &mut Gfx, bar: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        // Dock: píldora con iconos; el enfocado se expande con su nombre.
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

        // Ayuda contextual, a la derecha (se recorta por la derecha si no cabe).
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

/// Prompts de ayuda según el contexto (como `HelpComponent` de ES).
pub fn help(model: &Model, v: &View) -> Vec<(&'static str, &'static str)> {
    if let Some(m) = model.menus.last() {
        let mut h = vec![("A", "Elegir"), ("B", "Atrás")];
        if matches!(m.kind, MenuKind::Main) {
            h.push(("Start", "Cerrar"));
        }
        return h;
    }
    if let Focus::Dock(_) = model.focus {
        return vec![("A", "Abrir"), ("B", "Volver")];
    }
    match (model.tab, model.games.as_ref()) {
        (Tab::Dashboard, _) => vec![("A", "Abrir"), ("L1 R1", "Gaming"), ("Start", "Menú")],
        (Tab::Gaming, None) => vec![("A", "Entrar"), ("X", "Aleatorio"), ("Select", "Ordenar"), ("B", "Dashboard"), ("Start", "Menú")],
        (Tab::Gaming, Some(gv)) => {
            let style = Model::view_style(v.config, &gv.system_id);
            let mut h = vec![("A", "Lanzar"), ("B", "Atrás"), ("Y", "Favorito"), ("X", "Aleatorio"), ("Select", "Opciones")];
            h.push(if style == ViewStyle::Grid { ("L1 R1", "Sistema") } else { ("< >", "Sistema") });
            h
        }
    }
}

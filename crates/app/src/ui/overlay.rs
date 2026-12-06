//! Controller detection popup and mapping screen (EmulationStation's
//! `GuiDetectDevice` / `GuiInputConfig`).

use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::inputcfg::{input_label, DeviceKind};
use retrolaunch_core::mapper::{Detect, Mapper};

/// A modal screen that takes over all input.
pub enum Overlay {
    Detect(Detect),
    Mapper(Mapper),
}

impl Ui {
    pub(super) fn overlay(&mut self, g: &mut Gfx, screen: Rect, o: &Overlay) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        match o {
            Overlay::Detect(d) => {
                let panel = Rect::from_center(screen.center(), (720.0 * k).min(screen.w - 40.0 * k), 250.0 * k);
                self.card(g, panel, self.theme.metrics.radius_card * k, c.surface);
                let cx = panel.center().x;
                g.text_anchored("CONTROLLER DETECTED", FontId::Bold, 19.0 * k, c.text_dim, pt(cx, panel.y + 40.0 * k), 0.5, 0.5);
                g.text_fit(&d.name, FontId::Bold, 26.0 * k, c.text, Rect::new(panel.x + 24.0 * k, panel.y + 70.0 * k, panel.w - 48.0 * k, 40.0 * k), 0.5);
                g.text_anchored("HOLD A BUTTON ON YOUR DEVICE TO CONFIGURE IT", FontId::Regular, 18.0 * k, c.text, pt(cx, panel.y + 135.0 * k), 0.5, 0.5);
                self.progress_bar(g, Rect::from_center(pt(cx, panel.y + 175.0 * k), panel.w * 0.6, 12.0 * k), d.progress());
                g.text_anchored("Esc / right click: cancel", FontId::Regular, 15.0 * k, c.text_dim, pt(cx, panel.y + 215.0 * k), 0.5, 0.5);
            }
            Overlay::Mapper(m) => {
                let panel = Rect::from_center(screen.center(), (760.0 * k).min(screen.w - 40.0 * k), (screen.h - 60.0 * k).min(640.0 * k));
                self.card(g, panel, self.theme.metrics.radius_card * k, c.surface);
                let cx = panel.center().x;
                let title = match m.kind {
                    DeviceKind::Joystick => "CONFIGURING GAMEPAD",
                    DeviceKind::Keyboard => "CONFIGURING KEYBOARD",
                };
                g.text_anchored(title, FontId::Bold, 19.0 * k, c.text_dim, pt(cx, panel.y + 32.0 * k), 0.5, 0.5);
                g.text_fit(&m.name, FontId::Bold, 24.0 * k, c.text, Rect::new(panel.x + 24.0 * k, panel.y + 52.0 * k, panel.w - 48.0 * k, 34.0 * k), 0.5);

                // Rows: a window of the input list around the cursor.
                let row_h = 34.0 * k;
                let list_top = panel.y + 100.0 * k;
                let list_h = panel.h - 100.0 * k - 130.0 * k;
                let visible = ((list_h / row_h).floor() as usize).max(3);
                let n = m.inputs().len();
                let first = m.cursor.saturating_sub(visible / 2).min(n.saturating_sub(visible));
                for (row, (name, label)) in m.inputs().iter().enumerate().skip(first).take(visible) {
                    let r = Rect::new(panel.x + 24.0 * k, list_top + (row - first) as f32 * row_h, panel.w - 48.0 * k, row_h - 4.0 * k);
                    let current = row == m.cursor;
                    if current {
                        g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
                    }
                    let (fg, dim) = if current { (c.accent_text, c.accent_text.with_alpha_mul(0.85)) } else { (c.text, c.text_dim) };
                    g.text_anchored(label, FontId::Regular, 17.0 * k, fg, pt(r.x + 16.0 * k, r.center().y), 0.0, 0.5);
                    let value = m.bindings.get(*name).map_or_else(|| if row < m.cursor { "—".to_string() } else { String::new() }, |b| b.label());
                    g.text_anchored(&value, FontId::Bold, 16.0 * k, if value == "—" { dim } else { fg }, pt(r.right() - 16.0 * k, r.center().y), 1.0, 0.5);
                }

                // Prompt and hold-to-skip progress.
                let foot = panel.bottom() - 120.0 * k;
                match m.prompt() {
                    Some((name, _)) => {
                        let what = match m.kind {
                            DeviceKind::Joystick => format!("PRESS {}", input_label(name)),
                            DeviceKind::Keyboard => format!("PRESS A KEY FOR {}", input_label(name)),
                        };
                        g.text_anchored(&what, FontId::Bold, 22.0 * k, c.text, pt(cx, foot + 20.0 * k), 0.5, 0.5);
                        let skip = if m.kind == DeviceKind::Joystick { "HOLD A BUTTON TO SKIP" } else { "HOLD A KEY TO SKIP" };
                        g.text_anchored(skip, FontId::Regular, 15.0 * k, c.text_dim, pt(cx, foot + 50.0 * k), 0.5, 0.5);
                        self.progress_bar(g, Rect::from_center(pt(cx, foot + 74.0 * k), panel.w * 0.4, 8.0 * k), m.hold_progress());
                    }
                    None => {
                        g.text_anchored("PRESS THE SOUTH BUTTON TO CONFIRM", FontId::Bold, 22.0 * k, c.text, pt(cx, foot + 30.0 * k), 0.5, 0.5);
                    }
                }
                if let Some(msg) = &m.message {
                    g.text_anchored(msg, FontId::Bold, 16.0 * k, c.accent, pt(cx, foot + 98.0 * k), 0.5, 0.5);
                }
                let cancel = if m.kind == DeviceKind::Joystick { "Esc / right click: cancel" } else { "Right click: cancel" };
                g.text_anchored(cancel, FontId::Regular, 14.0 * k, c.text_dim, pt(panel.right() - 24.0 * k, panel.bottom() - 16.0 * k), 1.0, 0.5);
            }
        }
    }

    fn progress_bar(&self, g: &mut Gfx, r: Rect, p: f32) {
        let c = &self.theme.colors;
        g.fill_rrect(r, r.h / 2.0, c.text_dim.with_alpha_mul(0.3));
        if p > 0.0 {
            g.fill_rrect(Rect::new(r.x, r.y, (r.w * p).max(r.h), r.h), r.h / 2.0, c.accent);
        }
    }
}

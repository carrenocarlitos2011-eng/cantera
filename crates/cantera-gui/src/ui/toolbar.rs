//! Configurable, dockable tool rail (`Small28` / `Medium36` / `Large44` and
//! `LeftVertical` / `TopHorizontal` / `BottomCenterDock`) plus console zoom helpers.

use crate::app::{short_id, CanteraApp};
use crate::settings::{ToolbarDock, ToolbarSize};
use crate::theme::Palette;
use crate::tools::Tool;
use crate::ui::catalog::CatalogTarget;
use crate::ui_kit;
use eframe::egui::{self, Color32, Pos2, Rect, Sense};

pub const CONSOLE_FONT_MIN: f32 = 11.0;
pub const CONSOLE_FONT_MAX: f32 = 20.0;

pub fn clamp_console_font_size(size: f32) -> f32 {
    if !size.is_finite() {
        return 12.5;
    }
    size.clamp(CONSOLE_FONT_MIN, CONSOLE_FONT_MAX)
}

/// Snaps a dragged toolbar drop position to the nearest supported viewport edge.
pub fn nearest_dock(drop_pos: Pos2, viewport_rect: Rect) -> ToolbarDock {
    let d_left = (drop_pos.x - viewport_rect.left()).abs();
    let d_top = (drop_pos.y - viewport_rect.top()).abs();
    let d_bottom = (viewport_rect.bottom() - drop_pos.y).abs();
    if d_left <= d_top && d_left <= d_bottom {
        ToolbarDock::LeftVertical
    } else if d_top <= d_bottom {
        ToolbarDock::TopHorizontal
    } else {
        ToolbarDock::BottomCenterDock
    }
}

pub fn toolbar_button_px(size: ToolbarSize) -> f32 {
    match size {
        ToolbarSize::Small28 => 28.0,
        ToolbarSize::Medium36 => 36.0,
        ToolbarSize::Large44 => 44.0,
    }
}

impl CanteraApp {
    /// Configurable floating/docked tool rail inside `rect`.
    pub(crate) fn tool_rail(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) -> Rect {
        let s = self.locale.strings();
        let cfg = self.toolbar;
        let (pos, pivot) = match cfg.dock {
            ToolbarDock::LeftVertical => (
                rect.left_top() + egui::vec2(12.0, 12.0),
                egui::Align2::LEFT_TOP,
            ),
            ToolbarDock::TopHorizontal => (
                rect.center_top() + egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_TOP,
            ),
            ToolbarDock::BottomCenterDock => (
                rect.center_bottom() - egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_BOTTOM,
            ),
        };
        let horizontal = cfg.dock != ToolbarDock::LeftVertical;
        let btn_px = toolbar_button_px(cfg.size);

        ui_kit::floating(ctx, "tools", pos, pivot, rect, pal, |ui| {
            let draw_items = |ui: &mut egui::Ui| {
                // Drag handle to snap toolbar between Left / Top / Bottom edges
                let (h_rect, h_resp) = ui.allocate_exact_size(
                    if horizontal {
                        egui::vec2(14.0, btn_px)
                    } else {
                        egui::vec2(btn_px, 12.0)
                    },
                    Sense::drag(),
                );
                ui.painter().text(
                    h_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    egui_phosphor::regular::DOTS_SIX_VERTICAL,
                    egui::FontId::new(12.0, egui::FontFamily::Name(crate::theme::ICONS.into())),
                    pal.text_weak,
                );
                if h_resp.drag_stopped() {
                    if let Some(drop_pos) = ctx.input(|i| i.pointer.latest_pos()) {
                        self.toolbar.dock = nearest_dock(drop_pos, rect);
                    }
                }
                h_resp.context_menu(|ui| {
                    for (sz, lbl) in [
                        (ToolbarSize::Small28, "28 px"),
                        (ToolbarSize::Medium36, "36 px"),
                        (ToolbarSize::Large44, "44 px"),
                    ] {
                        ui.selectable_value(&mut self.toolbar.size, sz, lbl);
                    }
                    ui.separator();
                    ui.checkbox(&mut self.toolbar.show_labels, s.toolbar_labels);
                    ui.checkbox(&mut self.toolbar.show_shortcut_badges, s.toolbar_badges);
                });

                for (i, tool) in Tool::ALL.iter().enumerate() {
                    let hint = if i == 0 {
                        "Esc".to_string()
                    } else {
                        i.to_string()
                    };
                    let tip = format!("{} · {}: {hint}", tool.label(s), s.shortcut_label);
                    let glyph = crate::ui::overlays::tool_icon(*tool);
                    let selected = self.tool == *tool;
                    let mut text = ui_kit::icon(glyph).size((btn_px * 0.5).round());
                    if selected {
                        text = text.color(pal.accent_text);
                    }
                    let mut button = if cfg.show_labels {
                        egui::Button::new((text, egui::RichText::new(tool.label(s)).small()))
                            .min_size(egui::vec2(btn_px, btn_px))
                    } else {
                        egui::Button::new(text).min_size(egui::vec2(btn_px, btn_px))
                    };
                    if selected {
                        button = button.fill(pal.accent);
                    }
                    let resp = ui.add(button).on_hover_text(&tip);
                    if cfg.show_shortcut_badges {
                        let badge_pos = resp.rect.right_bottom() - egui::vec2(2.0, 1.0);
                        ui.painter().text(
                            badge_pos,
                            egui::Align2::RIGHT_BOTTOM,
                            &hint,
                            egui::FontId::monospace(8.5),
                            if selected {
                                pal.accent_text
                            } else {
                                pal.text_weak
                            },
                        );
                    }
                    if resp.clicked() {
                        self.tool = *tool;
                    }
                }
                ui.separator();
                let (r, response) =
                    ui.allocate_exact_size(egui::vec2(btn_px, btn_px), Sense::click());
                let swatch = Rect::from_center_size(
                    r.center(),
                    egui::vec2((btn_px - 10.0).max(16.0), (btn_px - 10.0).max(16.0)),
                );
                if let Some(id) = self.active.clone() {
                    if let Some(tex) = self.thumbs.get(ctx, &id) {
                        ui.painter().image(
                            tex.id(),
                            swatch,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        self.paint_swatch(ui, swatch, &id);
                    }
                }
                let border = if response.hovered() {
                    pal.accent
                } else {
                    pal.border
                };
                ui.painter()
                    .rect_stroke(swatch, 3, (1.0, border), egui::StrokeKind::Outside);
                let active = self.active.as_deref().map_or(s.none_label, short_id);
                if response
                    .on_hover_text(format!("{}: {active}", s.block_label))
                    .clicked()
                {
                    self.catalog
                        .open(CatalogTarget::ActiveBrush, self.active.as_deref());
                }
            };
            if horizontal {
                ui.horizontal(draw_items);
            } else {
                ui.vertical(draw_items);
            }
        })
        .response
        .rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn nearest_dock_snaps_to_left_top_and_bottom_edges() {
        let vp = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0));
        assert_eq!(
            nearest_dock(pos2(30.0, 350.0), vp),
            ToolbarDock::LeftVertical
        );
        assert_eq!(
            nearest_dock(pos2(500.0, 20.0), vp),
            ToolbarDock::TopHorizontal
        );
        assert_eq!(
            nearest_dock(pos2(500.0, 680.0), vp),
            ToolbarDock::BottomCenterDock
        );
    }

    #[test]
    fn console_font_zoom_clamps_between_11_and_20() {
        assert_eq!(clamp_console_font_size(5.0), 11.0);
        assert_eq!(clamp_console_font_size(14.5), 14.5);
        assert_eq!(clamp_console_font_size(40.0), 20.0);
        assert_eq!(clamp_console_font_size(f32::NAN), 12.5);
    }
}

//! Cursor-centered tool and recent-block picker.

use crate::i18n::Locale;
use crate::theme::{Palette, ICONS};
use crate::tools::Tool;
use crate::ui::overlays::tool_icon;
use cantera_core::BlockCatalog;
use cantera_world::BlockId;
use eframe::egui::{self, Pos2, Vec2};
use std::f32::consts::{FRAC_PI_4, FRAC_PI_8, TAU};

const DEADZONE: f32 = 16.0;
const INNER_RADIUS: f32 = 68.0;
const OUTER_RADIUS: f32 = 116.0;
const SECTORS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieChoice {
    Tool(Tool),
    Block(BlockId),
    Frame,
    FillSelection,
}

/// Sector zero points right. Indices increase clockwise in screen coordinates.
pub fn angle_to_sector(angle: f32) -> Option<usize> {
    angle
        .is_finite()
        .then(|| (((angle.rem_euclid(TAU) + FRAC_PI_8) / FRAC_PI_4).floor() as usize) % SECTORS)
}

pub fn pie_sector(center: Pos2, cursor: Pos2, deadzone: f32) -> Option<usize> {
    let delta = cursor - center;
    if !delta.is_finite() || delta.length() <= deadzone.max(0.0) {
        return None;
    }
    angle_to_sector(delta.angle())
}

#[derive(Default)]
pub struct PieMenu {
    center: Option<Pos2>,
}

impl PieMenu {
    pub fn is_open(&self) -> bool {
        self.center.is_some()
    }

    /// Call before viewport picking. While open, route viewport clicks to the menu.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        locale: Locale,
        pal: &Palette,
        catalog: &BlockCatalog,
        recent_blocks: &[BlockId],
    ) -> Option<PieChoice> {
        use egui_phosphor::regular as icon;
        let (pressed, released, cancel, clicked, cursor, click_pos) = ctx.input(|input| {
            let pressed = input.events.iter().any(|event| {
                matches!(event, egui::Event::Key {
                key: egui::Key::Q, pressed: true, repeat: false, modifiers, ..
            } if modifiers.is_none())
            });
            (
                pressed,
                input.key_released(egui::Key::Q),
                input.key_pressed(egui::Key::Escape) || !input.focused,
                input.pointer.primary_clicked(),
                input.pointer.hover_pos(),
                input.pointer.interact_pos(),
            )
        });
        if cancel {
            if self.center.take().is_some() {
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            }
            return None;
        }
        if pressed && !ctx.egui_wants_keyboard_input() {
            self.center = cursor;
        }
        let center = self.center?;
        let outer: [Option<PieChoice>; SECTORS] = std::array::from_fn(|sector| match sector {
            6 => Some(PieChoice::Frame),
            7 => Some(PieChoice::FillSelection),
            _ => recent_blocks.get(sector).copied().map(PieChoice::Block),
        });
        let pick = |pos: Pos2| {
            let sector = pie_sector(center, pos, DEADZONE)?;
            if pos.distance(center) >= INNER_RADIUS {
                outer[sector]
            } else {
                Some(PieChoice::Tool(Tool::ALL[sector + 1]))
            }
        };
        if clicked || released {
            self.center = None;
            return if clicked {
                click_pos
                    .filter(|pos| pos.distance(center) <= OUTER_RADIUS)
                    .and_then(pick)
            } else {
                cursor.and_then(pick)
            };
        }

        let hovered = cursor.and_then(pick);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("pie_menu"),
        ));
        let s = locale.strings();
        for (sector, outer_choice) in outer.into_iter().enumerate() {
            let tool = Tool::ALL[sector + 1];
            let inner_choice = PieChoice::Tool(tool);
            let angle = sector as f32 * FRAC_PI_4;
            let direction = Vec2::angled(angle);
            for (choice, low, high) in [
                (Some(inner_choice), DEADZONE, INNER_RADIUS),
                (outer_choice, INNER_RADIUS, OUTER_RADIUS),
            ] {
                let active = choice.is_some() && choice == hovered;
                let (fill, text) = if active {
                    (pal.accent, pal.accent_text)
                } else {
                    (pal.card_elevated, pal.text)
                };
                paint_wedge(&painter, center, angle, low..high, fill);
                let glyph = match choice {
                    Some(PieChoice::Tool(tool)) => tool_icon(tool),
                    Some(PieChoice::Block(_)) => icon::CUBE,
                    Some(PieChoice::Frame) => icon::CORNERS_OUT,
                    Some(PieChoice::FillSelection) => icon::PAINT_BUCKET,
                    None => continue,
                };
                painter.text(
                    center + direction * ((low + high) * 0.5),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::new(19.0, egui::FontFamily::Name(ICONS.into())),
                    text,
                );
            }
        }
        if let Some(choice) = hovered {
            let label = match choice {
                PieChoice::Tool(tool) => tool.label(s).into(),
                PieChoice::Block(block) => catalog
                    .names()
                    .display_block(&block.name(), locale.ui_lang()),
                PieChoice::Frame => s.frame_model.into(),
                PieChoice::FillSelection => s.fill_btn.into(),
            };
            let galley = painter.layout_no_wrap(label, egui::FontId::proportional(14.0), pal.text);
            let rect = egui::Align2::CENTER_TOP
                .anchor_size(center + egui::vec2(0.0, OUTER_RADIUS + 6.0), galley.size());
            painter.rect_filled(rect.expand(4.0), 4, pal.card_elevated);
            painter.galley(rect.min, galley, pal.text);
        }
        None
    }
}

fn paint_wedge(
    painter: &egui::Painter,
    center: Pos2,
    angle: f32,
    radii: std::ops::Range<f32>,
    fill: egui::Color32,
) {
    const SEGMENTS: u32 = 8;
    const HALF_ANGLE: f32 = FRAC_PI_8 - 0.018;
    let mut mesh = egui::Mesh::default();
    for i in 0..=SEGMENTS {
        let direction =
            Vec2::angled(angle - HALF_ANGLE + 2.0 * HALF_ANGLE * i as f32 / SEGMENTS as f32);
        mesh.colored_vertex(center + direction * (radii.start + 1.0), fill);
        mesh.colored_vertex(center + direction * (radii.end - 1.0), fill);
    }
    for i in 0..SEGMENTS {
        let index = 2 * i;
        mesh.add_triangle(index, index + 1, index + 3);
        mesh.add_triangle(index, index + 3, index + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pie_menu_sector_from_angle_maps_8_wedges_and_deadzone() {
        let center = egui::pos2(120.0, 80.0);
        for sector in 0..SECTORS {
            let angle = sector as f32 * FRAC_PI_4;
            let cursor = center + Vec2::angled(angle) * 32.0;
            assert_eq!(pie_sector(center, cursor, DEADZONE), Some(sector));
            assert_eq!(angle_to_sector(angle - TAU), Some(sector));
        }
        assert_eq!(angle_to_sector(FRAC_PI_8 - 0.01), Some(0));
        assert_eq!(angle_to_sector(FRAC_PI_8 + 0.01), Some(1));
        assert_eq!(angle_to_sector(-FRAC_PI_8 - 0.01), Some(7));
        assert_eq!(angle_to_sector(f32::NAN), None);
        assert_eq!(pie_sector(center, center, DEADZONE), None);
        assert_eq!(
            pie_sector(center, center + egui::vec2(DEADZONE, 0.0), DEADZONE),
            None
        );
    }
}

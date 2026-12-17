//! Diegetic WYSIWYG Sign editor and 9x3 Chest/Barrel inventory grid.

use crate::i18n::Strings;
use crate::theme::Palette;
use crate::ui::block_field::{block_field, BlockFieldCtx};
use eframe::egui::{self, Color32, Rect, Sense};

pub fn contextual_kind(block: cantera_world::BlockId) -> Option<crate::panels::entity::EntityKind> {
    use crate::panels::entity::{compatible_block, EntityKind};

    [
        EntityKind::Sign,
        EntityKind::Chest,
        EntityKind::Barrel,
        EntityKind::Banner,
    ]
    .into_iter()
    .find(|&kind| compatible_block(kind, block))
}

pub fn dye_rgb(dye: &str) -> Color32 {
    match dye {
        "white" => Color32::from_rgb(0xf0, 0xf0, 0xf0),
        "orange" => Color32::from_rgb(0xea, 0x7e, 0x35),
        "magenta" => Color32::from_rgb(0xbe, 0x49, 0xc9),
        "light_blue" => Color32::from_rgb(0x63, 0x87, 0xd2),
        "yellow" => Color32::from_rgb(0xfc, 0xdb, 0x5c),
        "lime" => Color32::from_rgb(0x70, 0xb9, 0x19),
        "pink" => Color32::from_rgb(0xf3, 0x8b, 0xaa),
        "gray" => Color32::from_rgb(0x4c, 0x4c, 0x4c),
        "light_gray" => Color32::from_rgb(0x9d, 0x9d, 0x97),
        "cyan" => Color32::from_rgb(0x15, 0x89, 0x91),
        "purple" => Color32::from_rgb(0x7e, 0x3d, 0xb5),
        "blue" => Color32::from_rgb(0x3c, 0x44, 0xaa),
        "brown" => Color32::from_rgb(0x83, 0x54, 0x32),
        "green" => Color32::from_rgb(0x5e, 0x7c, 0x16),
        "red" => Color32::from_rgb(0xb0, 0x2e, 0x26),
        _ => Color32::from_rgb(0x14, 0x14, 0x14),
    }
}

/// Renders a WYSIWYG wooden sign canvas with 4 centered editable lines in the
/// active dye color (and a subtle glow halo when `glow == true`).
pub fn wysiwyg_sign_canvas(
    ui: &mut egui::Ui,
    lines: &mut [String; 4],
    color_name: &str,
    glow: bool,
) {
    let wood_base = Color32::from_rgb(0x9c, 0x78, 0x4b);
    let wood_grain = Color32::from_rgb(0x88, 0x67, 0x3e);
    let ink = dye_rgb(color_name);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(260.0, 108.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4, wood_base);
    for i in 1..4 {
        let y = rect.top() + rect.height() * (i as f32 / 4.0);
        p.line_segment(
            [
                egui::pos2(rect.left() + 4.0, y),
                egui::pos2(rect.right() - 4.0, y),
            ],
            (1.0, wood_grain),
        );
    }
    p.rect_stroke(
        rect,
        4,
        (2.0, Color32::from_rgb(0x5a, 0x42, 0x25)),
        egui::StrokeKind::Inside,
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (idx, line) in lines.iter_mut().enumerate() {
            let mut edit = egui::TextEdit::singleline(line)
                .id_salt(("wysiwyg_sign_line", idx))
                .frame(egui::Frame::NONE)
                .align(egui::Align2::CENTER_CENTER)
                .text_color(ink)
                .desired_width(f32::INFINITY);
            if glow {
                edit = edit.font(egui::FontId::proportional(14.5));
            }
            let r = ui.add(edit);
            if glow && !line.is_empty() {
                ui.painter().rect_stroke(
                    r.rect.expand(1.0),
                    2,
                    (
                        1.0,
                        Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 80),
                    ),
                    egui::StrokeKind::Outside,
                );
            }
        }
    });
}

/// Moves, merges or swaps `items` (stored as `(item_id, count, slot)`) when
/// dragging from `src_slot` to `dst_slot` in a 27-slot (`9×3`) container.
pub fn chest_drop_slot(items: &mut Vec<(String, u8, u8)>, src_slot: u8, dst_slot: u8) {
    if src_slot == dst_slot || src_slot >= 27 || dst_slot >= 27 {
        return;
    }
    let src_idx = items.iter().position(|(_, _, s)| *s == src_slot);
    let Some(si) = src_idx else {
        return;
    };
    let dst_idx = items.iter().position(|(_, _, s)| *s == dst_slot);
    match dst_idx {
        None => {
            items[si].2 = dst_slot;
        }
        Some(di) => {
            if items[si].0 == items[di].0 {
                let total = items[di].1 as u16 + items[si].1 as u16;
                if total <= 64 {
                    items[di].1 = total as u8;
                    items.remove(si);
                } else {
                    items[di].1 = 64;
                    items[si].1 = (total - 64) as u8;
                }
            } else {
                items[si].2 = dst_slot;
                items[di].2 = src_slot;
            }
        }
    }
}

/// Splits a stack in half (`right-click`), placing the remainder in the first free slot.
pub fn chest_split_half(items: &mut Vec<(String, u8, u8)>, slot: u8) {
    let Some(si) = items.iter().position(|(_, _, s)| *s == slot) else {
        return;
    };
    if items[si].1 <= 1 {
        return;
    }
    let Some(free) = (0..27u8).find(|s| !items.iter().any(|(_, _, used)| used == s)) else {
        return;
    };
    let take = items[si].1 / 2;
    items[si].1 -= take;
    let id = items[si].0.clone();
    items.push((id, take, free));
}

pub fn chest_grid_ui(
    ui: &mut egui::Ui,
    pal: &Palette,
    s: &Strings,
    items: &mut Vec<(String, u8, u8)>,
    new_item: &mut String,
    bf_ctx: &mut BlockFieldCtx<'_>,
) {
    ui.weak(s.chest_drag_hint);
    let drag_id = ui.make_persistent_id("chest_drag_src");
    let mut drag_src: Option<u8> = ui.data_mut(|d| d.get_temp(drag_id));
    let mut pending_drop: Option<(u8, u8)> = None;
    let mut pending_split: Option<u8> = None;

    egui::Grid::new("chest_9x3")
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            for slot in 0..27u8 {
                let item = items.iter().find(|(_, _, sl)| *sl == slot).cloned();
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::click_and_drag());
                let is_drag = drag_src == Some(slot);
                ui.painter().rect_filled(
                    rect,
                    4,
                    if is_drag {
                        pal.accent_soft
                    } else {
                        pal.bg_sunken
                    },
                );
                ui.painter().rect_stroke(
                    rect,
                    4,
                    (
                        1.0,
                        if resp.hovered() {
                            pal.accent
                        } else {
                            pal.border
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                if let Some((id, count, _)) = &item {
                    if let Some(tex) = bf_ctx.thumbs.get(bf_ctx.ctx, id) {
                        ui.painter().image(
                            tex.id(),
                            rect.shrink(4.0),
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            id.chars().next().unwrap_or('?'),
                            egui::FontId::proportional(13.0),
                            pal.text,
                        );
                    }
                    ui.painter().text(
                        rect.right_bottom() - egui::vec2(2.0, 1.0),
                        egui::Align2::RIGHT_BOTTOM,
                        count.to_string(),
                        egui::FontId::monospace(10.0),
                        Color32::WHITE,
                    );
                    resp.clone().on_hover_text(format!("{id} ×{count}"));
                }
                if resp.drag_started() && item.is_some() {
                    drag_src = Some(slot);
                }
                if resp.hovered() && ui.input(|i| i.pointer.any_released()) {
                    if let Some(src) = drag_src {
                        pending_drop = Some((src, slot));
                        drag_src = None;
                    }
                }
                if resp.secondary_clicked() && item.is_some() {
                    pending_split = Some(slot);
                }
                if (slot + 1) % 9 == 0 {
                    ui.end_row();
                }
            }
        });

    if ui.input(|i| i.pointer.any_released()) {
        drag_src = None;
    }
    ui.data_mut(|d| {
        if let Some(s) = drag_src {
            d.insert_temp(drag_id, s);
        } else {
            d.remove::<u8>(drag_id);
        }
    });
    if let Some((src, dst)) = pending_drop {
        chest_drop_slot(items, src, dst);
    }
    if let Some(slot) = pending_split {
        chest_split_half(items, slot);
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        block_field(
            ui,
            "chest_insert_item",
            bf_ctx,
            new_item,
            Some("minecraft:stone"),
        );
        if ui
            .button(s.entity_add)
            .on_hover_text(s.chest_add_item)
            .clicked()
        {
            let trimmed = new_item.trim();
            if !trimmed.is_empty() {
                if let Some(free) = (0..27u8).find(|sl| !items.iter().any(|(_, _, u)| u == sl)) {
                    items.push((trimmed.to_string(), 1, free));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chest_grid_drag_drop_swaps_and_merges_matching_stacks() {
        let mut items = vec![
            ("minecraft:stone".to_string(), 32, 0),
            ("minecraft:stone".to_string(), 16, 1),
            ("minecraft:oak_log".to_string(), 8, 2),
        ];
        // Merge 32 stone (slot 0) onto 16 stone (slot 1) -> 48 stone in slot 1
        chest_drop_slot(&mut items, 0, 1);
        assert_eq!(items.len(), 2);
        assert!(items
            .iter()
            .any(|(id, c, s)| id == "minecraft:stone" && *c == 48 && *s == 1));

        // Swap 48 stone (slot 1) with 8 oak_log (slot 2)
        chest_drop_slot(&mut items, 1, 2);
        assert!(items
            .iter()
            .any(|(id, c, s)| id == "minecraft:stone" && *c == 48 && *s == 2));
        assert!(items
            .iter()
            .any(|(id, c, s)| id == "minecraft:oak_log" && *c == 8 && *s == 1));
    }
}

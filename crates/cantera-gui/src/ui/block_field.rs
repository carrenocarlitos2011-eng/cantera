//! Reusable `BlockField` widget: 3D thumbnail + autocomplete + catalog + eyedropper.

use crate::app::short_id;
use crate::i18n::Strings;
use crate::theme::Palette;
use crate::thumbs::Thumbs;
use crate::ui::catalog::{rank_autocomplete, thumb_tile_button, CatalogState, CatalogTarget};
use crate::ui_kit;
use eframe::egui::{self, Color32, Rect, Sense};

pub struct BlockFieldCtx<'a> {
    pub ctx: &'a egui::Context,
    pub pal: &'a Palette,
    pub s: &'a Strings,
    pub thumbs: &'a mut Thumbs,
    pub catalog: &'a mut CatalogState,
    pub active_eyedropper_field: &'a mut Option<String>,
}

pub struct BlockFieldResponse {
    pub changed: bool,
}

/// Visual block input with a 24 px 3D thumbnail, autocomplete popup (top 8),
/// Catalog button, 3D Eyedropper button and optional Clear button.
pub fn block_field(
    ui: &mut egui::Ui,
    id: &str,
    state: &mut BlockFieldCtx<'_>,
    value: &mut String,
    allow_empty_hint: Option<&str>,
) -> BlockFieldResponse {
    let mut changed = false;
    if let Some((fid, chosen)) = &state.catalog.pending_field_result {
        if fid == id {
            *value = chosen.clone();
            state.catalog.pending_field_result = None;
            changed = true;
        }
    }

    let popup_id = ui.make_persistent_id(("block_field_ac", id));
    ui.horizontal(|ui| {
        let (thumb_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
        let trimmed = value.trim().to_string();
        if !trimmed.is_empty() {
            if let Some(tex) = state.thumbs.get(state.ctx, &trimmed) {
                ui.painter().image(
                    tex.id(),
                    thumb_rect.shrink(1.0),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.painter()
                    .rect_filled(thumb_rect.shrink(2.0), 3, state.pal.bg_sunken);
            }
        } else {
            ui.painter()
                .rect_filled(thumb_rect.shrink(2.0), 3, state.pal.bg_sunken);
        }

        let mut edit = egui::TextEdit::singleline(value).desired_width(140.0);
        if let Some(hint) = allow_empty_hint {
            edit = edit.hint_text(hint);
        }
        let resp = ui.add(edit);
        if resp.changed() {
            changed = true;
            egui::Popup::open_id(ui.ctx(), popup_id);
        }
        if resp.has_focus() && !value.trim().is_empty() {
            egui::Popup::open_id(ui.ctx(), popup_id);
        }

        egui::Popup::from_response(&resp)
            .id(popup_id)
            .open_memory(None)
            .show(|ui| {
                let catalog = cantera_core::catalog::active();
                let matches = rank_autocomplete(&catalog, value, 8);
                if matches.is_empty() {
                    ui.weak("—");
                }
                for block in matches {
                    ui.horizontal(|ui| {
                        thumb_tile_button(ui, state.ctx, state.thumbs, &block.info.id, 20.0, false);
                        if ui
                            .selectable_label(false, short_id(&block.info.id))
                            .clicked()
                        {
                            *value = block.info.id.clone();
                            changed = true;
                            egui::Popup::close_id(ui.ctx(), popup_id);
                        }
                    });
                }
            });

        if ui
            .small_button(ui_kit::icon(egui_phosphor::regular::SQUARES_FOUR))
            .on_hover_text(state.s.open_catalog_tip)
            .clicked()
        {
            let initial = (!trimmed.is_empty()).then_some(trimmed.as_str());
            state
                .catalog
                .open(CatalogTarget::FieldBinding(id.to_string()), initial);
        }
        let picking = state.active_eyedropper_field.as_deref() == Some(id);
        if ui
            .selectable_label(picking, ui_kit::icon(egui_phosphor::regular::EYEDROPPER))
            .on_hover_text(state.s.eyedropper_field_tip)
            .clicked()
        {
            *state.active_eyedropper_field = if picking { None } else { Some(id.to_string()) };
        }
        if allow_empty_hint.is_some()
            && !value.is_empty()
            && ui
                .small_button("×")
                .on_hover_text(state.s.clear_field_tip)
                .clicked()
        {
            value.clear();
            changed = true;
        }
    });

    BlockFieldResponse { changed }
}

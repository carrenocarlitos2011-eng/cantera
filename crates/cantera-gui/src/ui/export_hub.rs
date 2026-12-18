//! Visual Export Hub (`Ctrl+E`) with 6 illustrated format cards.

use crate::app::CanteraApp;
use crate::ui::dialogs::adaptive_columns;
use crate::ui_kit;
use eframe::egui::{self, Sense};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormatCard {
    Schem,
    Litematic,
    SplitLitematic,
    StructureNbt,
    AnvilWorld,
    MaterialsList,
}

impl CanteraApp {
    pub(crate) fn export_hub_window(&mut self, ctx: &egui::Context) {
        if !self.export_hub_open {
            return;
        }
        let s = self.locale.strings();
        let pal = self.pal();
        let mut open = true;
        let mut picked: Option<ExportFormatCard> = None;
        let can_export = self.project.world.is_some() && !self.exporting;
        let screen = ctx.content_rect().size();
        let default_size = egui::vec2(510.0, 300.0).min(screen * 0.65);

        egui::Window::new(s.export_hub_title)
            .id(egui::Id::unique("export_hub_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .vscroll(true)
            .default_size(default_size)
            .min_size(egui::vec2(250.0, 180.0).min(default_size))
            .show(ctx, |ui| {
                let cards = [
                    (
                        ExportFormatCard::Schem,
                        egui_phosphor::regular::EXPORT,
                        s.exp_schem_title,
                        s.exp_schem_desc,
                    ),
                    (
                        ExportFormatCard::Litematic,
                        egui_phosphor::regular::CUBE,
                        s.exp_litematic_title,
                        s.exp_litematic_desc,
                    ),
                    (
                        ExportFormatCard::SplitLitematic,
                        egui_phosphor::regular::SQUARES_FOUR,
                        s.exp_parts_title,
                        s.exp_parts_desc,
                    ),
                    (
                        ExportFormatCard::StructureNbt,
                        egui_phosphor::regular::STACK,
                        s.exp_nbt_title,
                        s.exp_nbt_desc,
                    ),
                    (
                        ExportFormatCard::AnvilWorld,
                        egui_phosphor::regular::GLOBE,
                        s.exp_anvil_title,
                        s.exp_anvil_desc,
                    ),
                    (
                        ExportFormatCard::MaterialsList,
                        egui_phosphor::regular::LIST,
                        s.exp_materials_title,
                        s.exp_materials_desc,
                    ),
                ];

                let width = ui.available_width();
                let cols = adaptive_columns(width, 230.0, 10.0).min(3);
                let card_width = ((width - 10.0 * (cols - 1) as f32) / cols as f32).min(230.0);
                egui::Grid::new("export_hub_grid")
                    .spacing([10.0, 10.0])
                    .show(ui, |ui| {
                        for (idx, (kind, icon, title, desc)) in cards.iter().enumerate() {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(card_width, 92.0),
                                if can_export {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                },
                            );
                            let bg = if resp.hovered() && can_export {
                                pal.widget_hover
                            } else {
                                pal.card_elevated
                            };
                            let stroke = if resp.hovered() && can_export {
                                pal.accent
                            } else {
                                pal.border
                            };
                            ui.painter().rect_filled(rect, 8, bg);
                            ui.painter().rect_stroke(
                                rect,
                                8,
                                (1.0, stroke),
                                egui::StrokeKind::Inside,
                            );
                            let mut card_ui =
                                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)));
                            card_ui.shrink_clip_rect(rect.shrink(6.0));
                            card_ui.horizontal(|ui| {
                                ui.label(ui_kit::icon(icon).size(20.0).color(pal.accent));
                                ui.strong(*title);
                            });
                            card_ui.add_space(4.0);
                            card_ui.add(egui::Label::new(egui::RichText::new(*desc).weak()).wrap());
                            if resp.clicked() && can_export {
                                picked = Some(*kind);
                            }
                            if (idx + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });

        self.export_hub_open = open;
        if let Some(kind) = picked {
            self.export_hub_open = false;
            match kind {
                ExportFormatCard::Schem | ExportFormatCard::Litematic => self.export_dialog(),
                ExportFormatCard::SplitLitematic => self.export_parts_dialog(),
                ExportFormatCard::StructureNbt => self.export_nbt_parts_dialog(),
                ExportFormatCard::AnvilWorld => self.export_world_dialog(),
                ExportFormatCard::MaterialsList => self.export_materials_dialog(),
            }
        }
    }
}

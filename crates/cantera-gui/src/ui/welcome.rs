//! Illustrated Welcome screen with 4 quick actions and Recent Projects grid.

use crate::app::{file_name, CanteraApp};
use crate::panels::terrain::TerrainDialog;
use crate::theme::Palette;
use crate::ui::dialogs::adaptive_columns;
use crate::ui_kit;
use eframe::egui::{self, Rect, Sense};
use std::path::PathBuf;

impl CanteraApp {
    /// Logo, 4 quick-start cards, and recent projects shown while no model is loaded.
    pub(crate) fn empty_state(&mut self, ui: &mut egui::Ui, rect: Rect, pal: &Palette) {
        let s = self.locale.strings();
        let mut open_file = false;
        let mut open_terrain = false;
        let mut open_console = false;
        let mut open_recent: Option<PathBuf> = None;

        let inner = rect.shrink2(egui::vec2(24.0, 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let (logo_rect, _) =
                        ui.allocate_exact_size(egui::vec2(88.0, 88.0), Sense::hover());
                    ui_kit::paint_logo(ui.painter(), logo_rect, pal.text, pal.accent);
                    ui.add_space(6.0);
                    ui.heading(s.drop_here);
                    ui.weak(s.formats_hint);
                    ui.add_space(12.0);
                });

                let actions = [
                    (0, egui_phosphor::regular::CUBE, s.welcome_convert),
                    (1, egui_phosphor::regular::FOLDER_OPEN, s.welcome_open_schem),
                    (2, egui_phosphor::regular::MOUNTAINS, s.welcome_terrain),
                    (3, egui_phosphor::regular::ROBOT, s.welcome_console),
                ];
                let cols = adaptive_columns(ui.available_width(), 170.0, 10.0).min(4);
                ui.horizontal_wrapped(|ui| {
                    let _ = cols;
                    for (idx, glyph, label) in actions {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(165.0, 56.0), Sense::click());
                        ui.painter().rect_filled(
                            r,
                            8,
                            if resp.hovered() {
                                pal.widget_hover
                            } else {
                                pal.card_elevated
                            },
                        );
                        ui.painter().rect_stroke(
                            r,
                            8,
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
                        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(8.0)), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(ui_kit::icon(glyph).size(18.0).color(pal.accent));
                                ui.label(label);
                            });
                        });
                        if resp.clicked() {
                            match idx {
                                0 | 1 => open_file = true,
                                2 => open_terrain = true,
                                _ => open_console = true,
                            }
                        }
                    }
                });

                if !self.recent_projects.is_empty() {
                    ui.add_space(14.0);
                    ui.strong(s.recents_menu);
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for rp in &self.recent_projects {
                            let (r, resp) =
                                ui.allocate_exact_size(egui::vec2(190.0, 62.0), Sense::click());
                            ui.painter().rect_filled(
                                r,
                                6,
                                if resp.hovered() {
                                    pal.widget_hover
                                } else {
                                    pal.panel_base
                                },
                            );
                            ui.painter().rect_stroke(
                                r,
                                6,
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
                            ui.scope_builder(
                                egui::UiBuilder::new().max_rect(r.shrink(8.0)),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(file_name(&rp.path)).strong(),
                                            )
                                            .truncate(),
                                        );
                                        ui_kit::chip(
                                            ui,
                                            None,
                                            &rp.kind_badge,
                                            pal.accent_soft,
                                            pal.text,
                                        );
                                    });
                                    ui.label(
                                        ui_kit::num_text(format!(
                                            "{}×{}×{} · {} blk",
                                            rp.dims[0], rp.dims[1], rp.dims[2], rp.blocks
                                        ))
                                        .small()
                                        .color(pal.text_weak),
                                    );
                                },
                            );
                            if resp.clicked() {
                                open_recent = Some(rp.path.clone());
                            }
                        }
                    });
                }
            });
        });

        if open_file {
            self.pick_model();
        }
        if open_terrain {
            self.terrain.get_or_insert_with(TerrainDialog::default);
        }
        if open_console {
            self.agent.open = true;
        }
        if let Some(path) = open_recent {
            self.open(path);
        }
    }
}

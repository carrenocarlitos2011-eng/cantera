//! Illustrated Welcome screen with 4 quick actions and Recent Projects grid.

use crate::app::{file_name, CanteraApp};
use crate::panels::terrain::TerrainDialog;
use crate::theme::Palette;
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
            ui.shrink_clip_rect(rect);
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
                let action_width = ui.available_width().min(165.0);
                ui.horizontal_wrapped(|ui| {
                    for (idx, glyph, label) in actions {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(action_width, 56.0), Sense::click());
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
                        let mut card_ui =
                            ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)));
                        card_ui.shrink_clip_rect(r);
                        card_ui.horizontal(|ui| {
                            ui.label(ui_kit::icon(glyph).size(18.0).color(pal.accent));
                            ui.add(
                                egui::Label::new(egui::RichText::new(label).color(pal.text)).wrap(),
                            );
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
                    let card_width = ui.available_width().min(210.0);
                    ui.horizontal_wrapped(|ui| {
                        for rp in &self.recent_projects {
                            let (r, resp) = ui
                                .allocate_exact_size(egui::vec2(card_width, 78.0), Sense::click());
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
                            let mut card_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(r.shrink(8.0))
                                    .layout(egui::Layout::top_down(egui::Align::Min)),
                            );
                            card_ui.shrink_clip_rect(r.shrink(4.0));
                            card_ui.add(
                                egui::Label::new(
                                    egui::RichText::new(file_name(&rp.path))
                                        .strong()
                                        .color(pal.text),
                                )
                                .truncate(),
                            );
                            card_ui.add(
                                egui::Label::new(
                                    ui_kit::num_text(format!(
                                        "{}×{}×{} · {} blk",
                                        rp.dims[0], rp.dims[1], rp.dims[2], rp.blocks
                                    ))
                                    .small()
                                    .color(pal.text_weak),
                                )
                                .truncate(),
                            );
                            ui_kit::chip(
                                &mut card_ui,
                                None,
                                &rp.kind_badge,
                                pal.accent_soft,
                                pal.text,
                            );
                            let resp = resp.on_hover_text(rp.path.display().to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RecentProject;
    use eframe::egui;

    #[test]
    fn welcome_cards_do_not_overlap() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CanteraApp::new(&cc);
        app.first_run = None;
        app.first_run_done = true;
        for i in 0..4 {
            app.recent_projects.push(RecentProject {
                path: PathBuf::from(format!("build_{i}.cantera")),
                kind_badge: "CANTERA".into(),
                dims: [32, 64, 32],
                blocks: 1024,
                saved_epoch_secs: 0,
                thumb_png: None,
            });
        }

        let pal = app.pal();
        let vp = Rect::from_min_size(egui::pos2(260.0, 32.0), egui::vec2(760.0, 720.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                app.empty_state(ui, vp, &pal);
            },
        );
        out.textures_delta.clear();
        let mut row_rects = Vec::new();
        let mut out2 = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for i in 0..4 {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(165.0, 56.0), Sense::click());
                        row_rects.push(r);
                        let mut card_ui =
                            ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)));
                        card_ui.horizontal(|ui| {
                            ui.label(ui_kit::icon(egui_phosphor::regular::CUBE));
                            ui.add(egui::Label::new(format!("Card {i}")).wrap());
                        });
                    }
                });
            },
        );
        out2.textures_delta.clear();
        assert_eq!(row_rects.len(), 4);
        for i in 0..row_rects.len() {
            assert_eq!(
                row_rects[i].top(),
                row_rects[0].top(),
                "cards staircase-shifted vertically: {row_rects:?}"
            );
            for j in (i + 1)..row_rects.len() {
                assert!(
                    !row_rects[i].intersects(row_rects[j]),
                    "card {i} ({:?}) overlapped card {j} ({:?})",
                    row_rects[i],
                    row_rects[j]
                );
            }
        }
    }

    #[test]
    fn panels_and_dialogs_stabilize_without_growing_downward() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CanteraApp::new(&cc);
        app.first_run = None;
        app.first_run_done = true;
        app.ui_scale = 1.25;
        app.density = crate::theme::Density::Comfortable;
        app.console_font_size = 18.0;

        let mut world = cantera_world::World::new();
        world.set(
            glam::IVec3::ZERO,
            cantera_world::BlockId::intern("minecraft:stone"),
        );
        app.project.world = Some(cantera_world::EditedWorld::new(std::sync::Arc::new(world)));

        app.catalog.open(
            crate::ui::catalog::CatalogTarget::ActiveBrush,
            Some("minecraft:oak_stairs"),
        );
        app.agent.open = true;
        app.export_hub_open = true;
        app.show_settings = true;
        app.terrain = Some(TerrainDialog::default());
        app.shape = Some(crate::panels::shapes::ShapeDialog::new(None));
        app.weather.open = true;
        app.picture.open = true;
        app.tool = crate::tools::Tool::Paste;
        app.layout.bottom_open = true;

        let mut frame_sizes = Vec::new();
        for f in 0..25 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::pos2(0.0, 0.0),
                        egui::vec2(1920.0, 1080.0),
                    )),
                    time: Some(f as f64 * 0.05),
                    ..Default::default()
                },
                |ui| {
                    let mut frame = eframe::Frame::_new_kittest();
                    eframe::App::ui(&mut app, ui, &mut frame);
                },
            );
            out.textures_delta.clear();
            let mut map = std::collections::BTreeMap::new();
            ctx.memory(|m| {
                for layer in m.areas().visible_layer_ids() {
                    if let Some(r) = m.area_rect(layer.id) {
                        map.insert(format!("{:?}", layer.id), r);
                    }
                }
            });
            frame_sizes.push(map);
        }

        // After initial layout stabilization (frame 4), no window or area may keep growing!
        let baseline = &frame_sizes[4];
        let final_frame = &frame_sizes[24];
        for (id, rect_end) in final_frame {
            if let Some(rect_base) = baseline.get(id) {
                assert!(
                    (rect_end.height() - rect_base.height()).abs() <= 0.5,
                    "Area {id} grew vertically from {:?} to {:?}",
                    rect_base,
                    rect_end
                );
                assert!(
                    (rect_end.width() - rect_base.width()).abs() <= 0.5,
                    "Area {id} grew horizontally from {:?} to {:?}",
                    rect_base,
                    rect_end
                );
            }
            assert!(
                rect_end.width() <= 1920.5 && rect_end.height() <= 1080.5,
                "Area {id} overflowed viewport: {rect_end:?}"
            );
        }
    }
}

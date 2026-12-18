//! Illustrated Welcome screen with 4 quick actions and Recent Projects grid.

use crate::app::{file_name, CanteraApp};
use crate::panels::terrain::TerrainDialog;
use crate::settings::RecentProject;
use crate::theme::Palette;
use crate::ui::dialogs::adaptive_columns;
use crate::ui_kit;
use eframe::egui::{self, Rect, Sense, Ui};
use std::path::PathBuf;

fn recent_card(ui: &mut Ui, project: &RecentProject, width: f32, pal: &Palette) -> egui::Response {
    let margin = 10.0;
    let mut card = egui::Frame::new()
        .inner_margin(margin)
        .corner_radius(6)
        .begin(ui);
    card.content_ui.vertical(|body| {
        body.set_width((width - 2.0 * margin).max(0.0));
        let name = egui::RichText::new(file_name(&project.path))
            .strong()
            .color(pal.text);
        body.add(egui::Label::new(name).truncate());
        let [x, y, z] = project.dims;
        let details = ui_kit::num_text(format!("{x}×{y}×{z} · {} blk", project.blocks))
            .small()
            .color(pal.text_weak);
        body.add(egui::Label::new(details).truncate());
        ui_kit::chip(body, None, &project.kind_badge, pal.accent_soft, pal.text);
    });

    let rect = card.allocate_space(ui).rect;
    let response = ui.interact(rect, ui.scope_id().with(&project.path), Sense::click());
    card.frame.fill = if response.hovered() {
        pal.widget_hover
    } else {
        pal.panel_base
    };
    card.paint(ui);
    ui.painter().rect_stroke(
        rect,
        6,
        (
            1.0,
            if response.hovered() {
                pal.accent
            } else {
                pal.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    response.on_hover_text(project.path.display().to_string())
}

impl CanteraApp {
    /// Logo, 4 quick-start cards, and recent projects shown while no model is loaded.
    pub(crate) fn empty_state(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        pal: &Palette,
        intro_top: f32,
    ) {
        let s = self.locale.strings();
        let mut open_file = false;
        let mut open_terrain = false;
        let mut open_console = false;
        let mut open_recent: Option<PathBuf> = None;

        let mut inner = rect.shrink2(egui::vec2(24.0, 20.0));
        inner.min.y = intro_top.min(inner.max.y);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.shrink_clip_rect(rect);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui_kit::project_intro(ui, pal, s.drop_here, s.formats_hint, |p, logo_rect| {
                    ui_kit::paint_logo(p, logo_rect, pal.text, pal.accent);
                });
                ui.add_space(16.0);
                ui.spacing_mut().item_spacing =
                    ui.spacing().item_spacing.max(egui::Vec2::splat(12.0));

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
                    ui.label(egui::RichText::new(s.recents_menu).strong().color(pal.text));
                    ui.add_space(4.0);
                    let width = ui.available_width().min(230.0);
                    let spacing = ui.spacing().item_spacing;
                    let columns = adaptive_columns(ui.available_width(), width, spacing.x);
                    egui::Grid::new("recent_projects")
                        .spacing(spacing)
                        .show(ui, |ui| {
                            for (index, project) in self.recent_projects.iter().enumerate() {
                                if recent_card(ui, project, width, pal).clicked() {
                                    open_recent = Some(project.path.clone());
                                }
                                if (index + 1) % columns == 0 {
                                    ui.end_row();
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
    fn recent_cards_keep_names_and_metadata_inside_at_maximum_ui_scale() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CanteraApp::new(&cc);
        app.first_run = None;
        app.first_run_done = true;
        app.ui_scale = crate::theme::SCALE_MAX;
        app.density = crate::theme::Density::Comfortable;
        app.project.path = None;
        app.project.error = None;
        app.recent_projects.clear();
        for i in 0..4 {
            app.recent_projects.push(RecentProject {
                path: PathBuf::from(format!("long_project_name_{i}_with_extra_detail.cantera")),
                kind_badge: "CANTERA".into(),
                dims: [32, 64, 32],
                blocks: 1024,
                saved_epoch_secs: 0,
                thumb_png: None,
            });
        }
        let pal = app.pal();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1140.0, 850.0),
            )),
            ..Default::default()
        };
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(input.clone(), |ui| {
            eframe::App::ui(&mut app, ui, &mut frame)
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        let strings = app.locale.strings();
        let text_y = |label| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos.y),
                _ => None,
            })
        };
        for (left, right) in [
            (strings.drop_here, strings.nothing_converted),
            (strings.formats_hint, strings.empty_materials_hint),
        ] {
            let left = text_y(left).expect("welcome text is visible");
            let right = text_y(right).expect("materials empty-state text is visible");
            assert!(
                (left - right).abs() <= 0.5,
                "intro rows differ: {left} and {right}"
            );
        }
        assert!(text_y("Unaligned").is_none());
        let cards: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == pal.panel_base && rect.corner_radius.nw == 6 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(cards.len(), 4, "{cards:?}");
        for (index, card) in cards.iter().enumerate() {
            assert!(cards[index + 1..]
                .iter()
                .all(|other| !other.intersects(*card)));
            for expected in ["long_project_name_", "32×64×32", "CANTERA"] {
                assert!(
                    output.shapes.iter().any(|shape| match &shape.shape {
                        egui::Shape::Text(text) => {
                            let bounds = text.visual_bounding_rect();
                            text.galley.text().contains(expected)
                                && card.contains_rect(bounds)
                                && shape.clip_rect.contains_rect(bounds)
                        }
                        _ => false,
                    }),
                    "missing visible {expected} inside {card:?}"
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
        app.toolbar.dock = crate::settings::ToolbarDock::TopHorizontal;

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
        let gizmo = final_frame[&format!("{:?}", egui::Id::unique("gizmo_3d"))];
        let atmosphere = final_frame[&format!("{:?}", egui::Id::unique("atmosphere_pill"))];
        assert!(atmosphere.top() >= gizmo.bottom() + 11.5);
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

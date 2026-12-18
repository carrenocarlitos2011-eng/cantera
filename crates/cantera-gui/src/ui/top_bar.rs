use crate::app::*;
use crate::panels::agent::{link_state, link_text, LinkState};
use crate::panels::entity::{error_text as entity_error_text, EntityDialog, EntityKind};
use crate::panels::terrain::TerrainDialog;
use crate::panels::world_tools::{stats, tools_enabled};
use crate::theme::{self};
use crate::ui_kit;
use crate::workspaces::WorkspacePreset;
use eframe::egui::{self};

fn project_badge(path: Option<&std::path::Path>, has_script: bool) -> &'static str {
    if has_script {
        return "PY";
    }
    let Some(ext) = path.and_then(|p| p.extension()).and_then(|e| e.to_str()) else {
        return "VOXEL";
    };
    if ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf") {
        "GLB"
    } else if ext.eq_ignore_ascii_case("obj") {
        "OBJ"
    } else if ext.eq_ignore_ascii_case("stl") {
        "STL"
    } else if ext.eq_ignore_ascii_case("schem") {
        "SCHEM"
    } else if ext.eq_ignore_ascii_case("litematic") {
        "LITEMATIC"
    } else if ext.eq_ignore_ascii_case("py") {
        "PY"
    } else if ext.eq_ignore_ascii_case("cantera") {
        "CANTERA"
    } else {
        "3D"
    }
}

impl CanteraApp {
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as icon;
        let s = self.locale.strings();
        let pal = self.pal();
        let ic = |glyph: &str, text: &str| (ui_kit::icon(glyph), text.to_owned());
        egui::MenuBar::new().ui(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            ui_kit::paint_logo(ui.painter(), rect, pal.text, pal.accent);
            ui.label(
                egui::RichText::new("cantera")
                    .family(egui::FontFamily::Name(theme::SEMIBOLD.into())),
            );
            ui.add_space(8.0);
            ui.menu_button(s.menu_file, |ui| {
                if ui.button(ic(icon::FOLDER_OPEN, s.open)).clicked() {
                    self.pick_model();
                }
                let mut open_recent = None;
                ui.menu_button(ic(icon::CLOCK_COUNTER_CLOCKWISE, s.recents_menu), |ui| {
                    if self.recent_projects.is_empty() {
                        ui.weak(s.no_recent_projects);
                    }
                    ui.set_max_width(320.0);
                    egui::ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() * 0.5)
                        .show(ui, |ui| {
                            for rp in &self.recent_projects {
                                let title =
                                    egui::RichText::new(file_name(&rp.path)).color(pal.text);
                                if ui
                                    .add(egui::Button::new(title).wrap())
                                    .on_hover_text(rp.path.display().to_string())
                                    .clicked()
                                {
                                    open_recent = Some(rp.path.clone());
                                    ui.close();
                                }
                            }
                        });
                });
                if let Some(p) = open_recent {
                    self.open(p);
                }
                let can_save = self.project.world.is_some() && !self.saving;
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(ic(icon::FLOPPY_DISK, s.save_project)),
                    )
                    .clicked()
                {
                    self.save_project(false);
                }
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(ic(icon::FLOPPY_DISK, s.save_project_as)),
                    )
                    .clicked()
                {
                    self.save_project(true);
                }
                let can_export = self.project.world.is_some() && !self.exporting;
                if ui
                    .add_enabled(can_export, egui::Button::new(ic(icon::EXPORT, s.export)))
                    .clicked()
                {
                    self.export_hub_open = true;
                }
                if ui
                    .add_enabled(
                        self.project.world.is_some() && !self.rendering,
                        egui::Button::new(ic(icon::CAMERA, s.save_picture)),
                    )
                    .clicked()
                {
                    self.picture.open = true;
                }
                ui.separator();
                if ui.button(ic(icon::GEAR, s.settings)).clicked() {
                    self.show_settings = true;
                }
            });
            ui.menu_button(s.menu_edit, |ui| {
                let undo_tip = self
                    .project
                    .history
                    .next_undo()
                    .map(|_| s.undo)
                    .unwrap_or(s.undo);
                if ui
                    .add_enabled(
                        !self.project.history.is_empty(),
                        egui::Button::new(ic(icon::ARROW_COUNTER_CLOCKWISE, undo_tip)),
                    )
                    .clicked()
                {
                    self.undo();
                }
                if ui
                    .add_enabled(
                        self.project.history.next_redo().is_some(),
                        egui::Button::new(ic(icon::ARROW_CLOCKWISE, s.redo)),
                    )
                    .clicked()
                {
                    self.redo();
                }
            });
            ui.menu_button(s.menu_view, |ui| {
                if ui.button(ic(icon::CORNERS_OUT, s.frame_model)).clicked() {
                    self.frame();
                }
                let mut show_orig = self.comparison_mode != crate::app::ComparisonMode::Off;
                if ui
                    .add_enabled(
                        self.has_original(),
                        egui::Checkbox::new(&mut show_orig, ic(icon::EYE, s.show_original)),
                    )
                    .on_disabled_hover_text(s.no_original_hint)
                    .changed()
                {
                    self.comparison_mode = if show_orig {
                        crate::app::ComparisonMode::Opacity
                    } else {
                        crate::app::ComparisonMode::Off
                    };
                }
                ui.checkbox(&mut self.show_dimensions, s.show_dimensions);
                ui.checkbox(&mut self.ao_enabled, s.smooth_ao);
            });
            ui.menu_button(s.menu_tools, |ui| {
                let on = tools_enabled(&self.project);
                if ui
                    .add_enabled(on, egui::Button::new(ic(icon::LINK, s.connect_blocks)))
                    .clicked()
                {
                    self.connect();
                }
                if ui
                    .add_enabled(on, egui::Button::new(ic(icon::SNOWFLAKE, s.weather)))
                    .clicked()
                {
                    self.weather.open = true;
                }
                if ui
                    .add_enabled(on, egui::Button::new(ic(icon::CHART_BAR, s.stats)))
                    .clicked()
                {
                    self.stats = self.project.world.as_ref().map(stats);
                }
                if ui
                    .add_enabled(on, egui::Button::new(s.compact_world))
                    .clicked()
                {
                    if let Some(world) = self.project.world.as_mut() {
                        world.compact();
                        self.status_note = Some(s.compact_done.to_string());
                    }
                }
                if ui.button(ic(icon::MOUNTAINS, s.terrain)).clicked() {
                    self.terrain.get_or_insert_with(TerrainDialog::default);
                }
                ui.separator();
                let cell = self
                    .selection
                    .filter(|sel| sel.a == sel.b)
                    .map(|sel| sel.a)
                    .filter(|_| self.project.world.is_some());
                for (kind, label) in [
                    (EntityKind::Sign, s.entity_sign),
                    (EntityKind::Chest, s.entity_chest),
                    (EntityKind::Barrel, s.entity_barrel),
                    (EntityKind::Banner, s.entity_banner),
                ] {
                    if ui
                        .add_enabled(cell.is_some(), egui::Button::new(label))
                        .on_disabled_hover_text(s.entity_selection)
                        .clicked()
                    {
                        if let Some(pos) = cell {
                            if let Some(world) = self.project.world.as_ref() {
                                let version =
                                    self.project.mc.map_or(i32::MAX, |mc| mc.data_version);
                                match EntityDialog::from_world(kind, pos, world, version) {
                                    Ok(dialog) => {
                                        self.entity_dialog = Some(dialog);
                                        self.viewport_edit.entity_popover = false;
                                    }
                                    Err(e) => self.project.error = Some(entity_error_text(&e, s)),
                                }
                            }
                        }
                    }
                }
                ui.separator();
                if ui.button(ic(icon::ROBOT, s.agent)).clicked() {
                    self.agent.open = true;
                }
            });
            ui.separator();
            if ui
                .add_enabled(
                    !self.project.history.is_empty(),
                    egui::Button::new(ui_kit::icon(icon::ARROW_COUNTER_CLOCKWISE)),
                )
                .on_hover_text(s.undo)
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(
                    self.project.history.next_redo().is_some(),
                    egui::Button::new(ui_kit::icon(icon::ARROW_CLOCKWISE)),
                )
                .on_hover_text(s.redo)
                .clicked()
            {
                self.redo();
            }
            egui::ComboBox::from_id_salt("workspace_preset")
                .selected_text(self.workspace.label(s))
                .show_ui(ui, |ui| {
                    for preset in WorkspacePreset::ALL {
                        if ui
                            .selectable_value(&mut self.workspace, preset, preset.label(s))
                            .clicked()
                        {
                            self.layout = preset.default_layout();
                            self.zen.active = false;
                        }
                    }
                });
            if ui_kit::icon_button(
                ui,
                &pal,
                icon::ARROWS_OUT_SIMPLE,
                self.zen.active,
                s.zen_mode,
            )
            .clicked()
            {
                self.zen.toggle(&mut self.layout);
            }
            // Center: active project chip (truncates cleanly on narrow windows).
            let active_path = self
                .script_session
                .as_ref()
                .map(|sess| sess.script.as_path())
                .or(self.project.path.as_deref());
            if active_path.is_some() || self.project.world.is_some() {
                let name = active_path.map_or_else(|| s.voxel_build_title.to_string(), file_name);
                let badge = project_badge(active_path, self.script_session.is_some());
                ui.separator();
                egui::Frame::new()
                    .fill(pal.widget)
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.set_max_width(220.0);
                        ui.add(egui::Label::new(egui::RichText::new(name).small()).truncate());
                        ui_kit::chip(ui, None, badge, pal.panel, pal.text_weak);
                        if self.project.unsaved {
                            ui.label(egui::RichText::new("•").color(pal.accent))
                                .on_hover_text(s.unsaved_changes_tip);
                        }
                    });
            }
            // Right: AI Bridge indicator, Command Palette, Undo timeline, quick capture, and primary Export CTA.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The menu entry carries the shortcut; the button stays short.
                let label = s.export.split(" (").next().unwrap_or(s.export);
                let can_export = self.project.world.is_some() && !self.exporting;
                let clicked = ui
                    .add_enabled_ui(can_export, |ui| {
                        ui_kit::primary_button(ui, &pal, Some(icon::EXPORT), label)
                    })
                    .inner
                    .clicked();
                if clicked {
                    self.export_hub_open = true;
                }
                if ui
                    .add_enabled(
                        self.project.world.is_some() && !self.rendering,
                        egui::Button::new(ui_kit::icon(icon::CAMERA)),
                    )
                    .on_hover_text(s.quick_capture)
                    .clicked()
                {
                    self.picture.open = true;
                }
                if self.project.world.is_some() && self.project.history.total_len() > 0 {
                    let catalog = cantera_core::catalog::active();
                    let strip = crate::ui::undo_strip::UndoStrip::new(16);
                    if let Some(target) =
                        strip.show(ui, &self.project.history, &catalog, self.locale)
                    {
                        let current = self.project.history.len();
                        let cells = if target < current {
                            crate::ui::undo_strip::UndoStrip::undo_to(&mut self.project, target)
                        } else {
                            crate::ui::undo_strip::UndoStrip::redo_to(&mut self.project, target)
                        };
                        self.remesh_cells(&cells);
                    }
                }
                if ui_kit::icon_button(
                    ui,
                    &pal,
                    icon::MAGNIFYING_GLASS,
                    self.palette_open,
                    s.palette_title,
                )
                .clicked()
                {
                    self.palette_open = !self.palette_open;
                    self.palette_query.clear();
                    self.palette_selected = 0;
                }
                let link = link_state(self.live.as_ref());
                let pulse = ui_kit::job_pulse(
                    ui.ctx(),
                    self.busy || self.meshing || self.shaping || self.exporting,
                );
                let link_color = match link {
                    LinkState::Connected => pal.accent.gamma_multiply(pulse),
                    LinkState::Waiting | LinkState::Off => pal.text_weak.gamma_multiply(pulse),
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(icon::ROBOT).color(link_color))
                            .frame(false),
                    )
                    .on_hover_text(link_text(link, s))
                    .clicked()
                {
                    self.agent.open = !self.agent.open;
                }
            });
        });
    }
}

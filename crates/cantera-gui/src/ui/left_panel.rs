use crate::app::*;
use crate::panels::terrain::TerrainDialog;
use crate::ui_kit;
use cantera_core::{version, FillMode, PaletteSource, SizeSpec, Up, PRESETS};
use cantera_world::EditedWorld;
use eframe::egui::{self};
use glam::IVec3;
use std::path::Path;
use std::time::{Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceContext {
    Empty,
    Mesh3d,
    PythonScript,
    VoxelBuild,
}

pub fn source_context(path: Option<&Path>, has_world: bool, has_script: bool) -> SourceContext {
    if has_script || path.is_some_and(is_script) {
        return SourceContext::PythonScript;
    }
    match path {
        Some(p) if is_schematic(p) || is_project(p) => SourceContext::VoxelBuild,
        Some(_) => SourceContext::Mesh3d,
        None if has_world => SourceContext::VoxelBuild,
        None => SourceContext::Empty,
    }
}

impl CanteraApp {
    pub(crate) fn conversion_panel(&mut self, ui: &mut egui::Ui) {
        let s = self.locale.strings();
        ui.horizontal(|ui| {
            ui.heading(s.conversion);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(ui_kit::icon(egui_phosphor::regular::CARET_LEFT))
                    .on_hover_text(s.collapse_panel)
                    .clicked()
                {
                    self.layout.left_open = false;
                }
            });
        });
        let ctx_kind = source_context(
            self.project.path.as_deref(),
            self.project.world.is_some(),
            self.script_session.is_some(),
        );
        ui_kit::section_with_icon(
            ui,
            "model",
            Some(egui_phosphor::regular::CUBE),
            s.section_model,
            true,
            |ui| {
                match &self.project.path {
                    Some(p) => ui.label(file_name(p)),
                    None => ui.weak(s.no_model_hint),
                };
                if ctx_kind == SourceContext::VoxelBuild
                    && self.project.path.as_deref().is_some_and(is_schematic)
                {
                    ui.label(s.schematic_fixed_hint);
                }
            },
        );
        match ctx_kind {
            SourceContext::Empty => return,
            SourceContext::PythonScript => {
                let mut reload = false;
                let mut grid_changed = false;
                ui_kit::section_with_icon(
                    ui,
                    "script_ctx",
                    Some(egui_phosphor::regular::CODE),
                    s.source_script_title,
                    true,
                    |ui| {
                        if let Some(sess) = &self.script_session {
                            ui.label(file_name(&sess.script));
                            if let Some(ms) = sess.last_script_ms {
                                ui.label(ui_kit::num_text(format!(
                                    "{}: {ms:.1} ms",
                                    s.last_run_secs
                                )));
                            }
                            if sess.run_started.is_none() && ui.button(s.run_reload).clicked() {
                                reload = true;
                            }
                        }
                        ui.weak(format!("{}: {}", s.agent_edits, self.project.history.len()));
                    },
                );
                ui_kit::section_with_icon(
                    ui,
                    "version",
                    Some(egui_phosphor::regular::GAME_CONTROLLER),
                    s.section_version,
                    false,
                    |ui| {
                        grid_changed = self.version_combo(ui);
                    },
                );
                if reload {
                    if let (Some(sess), Some(pool)) =
                        (&mut self.script_session, &mut self.script_pool)
                    {
                        sess.start_run(pool, None, Some(SystemTime::now()));
                    }
                }
                if grid_changed {
                    self.request_convert(false);
                }
                return;
            }
            SourceContext::VoxelBuild => {
                ui_kit::section_with_icon(
                    ui,
                    "voxel_ctx",
                    Some(egui_phosphor::regular::CUBE),
                    s.voxel_build_title,
                    true,
                    |ui| {
                        if let Some(b) = self.project.world.as_ref().and_then(EditedWorld::bounds) {
                            let dim = b.max - b.min + IVec3::ONE;
                            ui.label(ui_kit::num_text(format!(
                                "{}: {}×{}×{}",
                                s.dimensions_label, dim.x, dim.y, dim.z
                            )));
                            ui.label(ui_kit::num_text(format!(
                                "{}: ({}, {}, {})",
                                s.origin_offset, b.min.x, b.min.y, b.min.z
                            )));
                        }
                        ui.label(ui_kit::num_text(format!(
                            "{}: {}",
                            s.volume_label, self.project.total
                        )));
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button(s.terrain.trim_end_matches('…')).clicked() {
                                self.terrain.get_or_insert_with(TerrainDialog::default);
                            }
                            if ui.small_button(s.weather.trim_end_matches('…')).clicked() {
                                self.weather.open = true;
                            }
                            if ui.small_button(s.compact_world).clicked() {
                                if let Some(world) = self.project.world.as_mut() {
                                    world.compact();
                                    self.status_note = Some(s.compact_done.to_string());
                                }
                            }
                        });
                    },
                );
                let mut changed = false;
                ui_kit::section_with_icon(
                    ui,
                    "version",
                    Some(egui_phosphor::regular::GAME_CONTROLLER),
                    s.section_version,
                    false,
                    |ui| {
                        changed = self.version_combo(ui);
                    },
                );
                if changed {
                    self.request_convert(false);
                }
                return;
            }
            SourceContext::Mesh3d => {}
        }

        let mut model_changed = false;
        let mut grid_changed = false;
        let mut debounced = false;

        ui_kit::section_with_icon(
            ui,
            "size",
            Some(egui_phosphor::regular::ARROWS_OUT),
            s.section_size,
            true,
            |ui| {
                ui.horizontal(|ui| {
                    for (mode, label) in [
                        (SizeMode::Size, s.longest_side),
                        (SizeMode::Height, s.height_label),
                        (SizeMode::Scale, s.scale_label),
                    ] {
                        model_changed |= ui.radio_value(&mut self.size_mode, mode, label).changed();
                    }
                });
                let pal = self.pal();
                let value_changed = match self.size_mode {
                    SizeMode::Scale => ui
                        .add(
                            egui::DragValue::new(&mut self.scale_value)
                                .range(0.001..=1000.0)
                                .speed(0.01)
                                .suffix(s.blocks_per_unit),
                        )
                        .changed(),
                    SizeMode::Size => ui_kit::scrubby_slider(
                        ui,
                        &pal,
                        "",
                        &mut self.size_value,
                        1..=4096,
                        &[32, 64, 128, 256, 512],
                    ),
                    SizeMode::Height => ui
                        .add(
                            egui::DragValue::new(&mut self.size_value)
                                .range(1..=4096)
                                .suffix(s.blocks_unit),
                        )
                        .changed(),
                };
                debounced |= value_changed;
                self.project.model.size = match self.size_mode {
                    SizeMode::Size => SizeSpec::Size(self.size_value),
                    SizeMode::Height => SizeSpec::Height(self.size_value),
                    SizeMode::Scale => SizeSpec::Scale(self.scale_value),
                };

                let up_text = |u: Option<Up>| match u {
                    None => s.auto_label,
                    Some(Up::Y) => "Y",
                    Some(Up::Z) => "Z",
                };
                egui::ComboBox::from_label(s.up_axis)
                    .selected_text(up_text(self.project.model.up))
                    .show_ui(ui, |ui| {
                        for u in [None, Some(Up::Y), Some(Up::Z)] {
                            model_changed |= ui
                                .selectable_value(&mut self.project.model.up, u, up_text(u))
                                .changed();
                        }
                    });
            },
        );

        ui_kit::section_with_icon(
            ui,
            "fill",
            Some(egui_phosphor::regular::PAINT_BUCKET),
            s.section_fill,
            true,
            |ui| {
                let grid = &mut self.project.grid;
                egui::ComboBox::from_label(s.section_fill)
                    .selected_text(match grid.fill {
                        FillMode::Hollow => s.hollow,
                        FillMode::Solid => s.solid,
                    })
                    .show_ui(ui, |ui| {
                        grid_changed |= ui
                            .selectable_value(&mut grid.fill, FillMode::Hollow, s.hollow)
                            .changed();
                        grid_changed |= ui
                            .selectable_value(&mut grid.fill, FillMode::Solid, s.solid)
                            .changed();
                    });
                ui.add_enabled_ui(grid.fill == FillMode::Solid, |ui| {
                    ui.label(s.interior_fill_label);
                    let pal = self.theme.palette_with(self.accent, self.card_opacity);
                    let ctx = ui.ctx().clone();
                    let mut bf = crate::ui::block_field::BlockFieldCtx {
                        ctx: &ctx,
                        pal: &pal,
                        s,
                        thumbs: &mut self.thumbs,
                        catalog: &mut self.catalog,
                        active_eyedropper_field: &mut self.eyedropper_field,
                    };
                    let r = crate::ui::block_field::block_field(
                        ui,
                        "conv_interior",
                        &mut bf,
                        &mut self.interior_text,
                        Some(s.interior_fill_hint),
                    );
                    if r.changed {
                        let value =
                            Some(self.interior_text.trim().to_string()).filter(|s| !s.is_empty());
                        if value != grid.interior {
                            grid.interior = value;
                            grid_changed = true;
                        }
                    }
                });
            },
        );

        ui_kit::section_with_icon(
            ui,
            "blocks",
            Some(egui_phosphor::regular::SQUARES_FOUR),
            s.section_blocks,
            true,
            |ui| {
                let grid = &mut self.project.grid;
                let palette_text = match &grid.palette {
                    PaletteSource::Preset(name) => name.clone(),
                    PaletteSource::File(p) => file_name(p),
                };
                let mut pick_palette = false;
                let ctx = ui.ctx().clone();
                egui::ComboBox::from_label(s.palette_label)
                    .selected_text(palette_text)
                    .show_ui(ui, |ui| {
                        for preset in PRESETS {
                            let selected =
                                matches!(&grid.palette, PaletteSource::Preset(p) if p == preset);
                            ui.horizontal(|ui| {
                                if ui.selectable_label(selected, *preset).clicked() && !selected {
                                    grid.palette = PaletteSource::Preset(preset.to_string());
                                    grid_changed = true;
                                }
                                for bid in cantera_core::blocks::representative_blocks(preset) {
                                    crate::ui::catalog::thumb_tile_button(
                                        ui,
                                        &ctx,
                                        &mut self.thumbs,
                                        bid,
                                        16.0,
                                        false,
                                    );
                                }
                            });
                        }
                        pick_palette = ui.selectable_label(false, s.file_ellipsis).clicked();
                    });
                if pick_palette {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Palette", &["txt"])
                        .pick_file()
                    {
                        grid.palette = PaletteSource::File(path);
                        grid_changed = true;
                    }
                }

                ui.label(s.single_block_label);
                let pal = self.theme.palette_with(self.accent, self.card_opacity);
                let ctx = ui.ctx().clone();
                let mut bf = crate::ui::block_field::BlockFieldCtx {
                    ctx: &ctx,
                    pal: &pal,
                    s,
                    thumbs: &mut self.thumbs,
                    catalog: &mut self.catalog,
                    active_eyedropper_field: &mut self.eyedropper_field,
                };
                let r = crate::ui::block_field::block_field(
                    ui,
                    "conv_single_block",
                    &mut bf,
                    &mut self.block_text,
                    Some(s.single_block_hint),
                );
                if r.changed {
                    let value = Some(self.block_text.trim().to_string()).filter(|s| !s.is_empty());
                    if value != grid.block {
                        grid.block = value;
                        grid_changed = true;
                    }
                }

                let colors_text = grid
                    .colors
                    .as_deref()
                    .map_or_else(|| s.bundled.to_string(), file_name);
                let mut pick_colors = false;
                egui::ComboBox::from_label(s.color_table_label)
                    .selected_text(colors_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(grid.colors.is_none(), s.bundled)
                            .clicked()
                            && grid.colors.is_some()
                        {
                            grid.colors = None;
                            grid_changed = true;
                        }
                        pick_colors = ui.selectable_label(false, s.file_ellipsis).clicked();
                    });
                if pick_colors {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Color table", &["json"])
                        .pick_file()
                    {
                        grid.colors = Some(path);
                        grid_changed = true;
                    }
                }
            },
        );

        ui_kit::section_with_icon(
            ui,
            "version",
            Some(egui_phosphor::regular::GAME_CONTROLLER),
            s.section_version,
            false,
            |ui| {
                grid_changed |= self.version_combo(ui);
            },
        );

        if debounced {
            self.debounce.push(Instant::now(), ());
        }
        if model_changed || grid_changed {
            self.request_convert(false);
        }
    }

    /// The version to export for; `true` when it changed.
    pub(crate) fn version_combo(&mut self, ui: &mut egui::Ui) -> bool {
        let s = self.locale.strings();
        let grid = &mut self.project.grid;
        let auto = match self.game {
            Some(v) => format!("{}: {} ({})", s.auto_label, v.name, s.auto_version_game),
            None => format!(
                "{}: {} ({})",
                s.auto_label,
                version::latest().name,
                s.auto_version_newest
            ),
        };
        let mut changed = false;
        egui::ComboBox::from_label(s.section_version)
            .selected_text(grid.mc_version.clone().unwrap_or_else(|| auto.clone()))
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(&mut grid.mc_version, None, auto)
                    .on_hover_text(s.version_jar_hint)
                    .changed();
                for v in version::VERSIONS.iter().rev() {
                    changed |= ui
                        .selectable_value(&mut grid.mc_version, Some(v.name.to_string()), v.name)
                        .changed();
                }
            });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_context_matches_loaded_input() {
        assert_eq!(source_context(None, false, false), SourceContext::Empty);
        assert_eq!(
            source_context(Some(Path::new("helmet.glb")), true, false),
            SourceContext::Mesh3d
        );
        assert_eq!(
            source_context(Some(Path::new("castle.py")), true, true),
            SourceContext::PythonScript
        );
        assert_eq!(
            source_context(Some(Path::new("house.schem")), true, false),
            SourceContext::VoxelBuild
        );
        assert_eq!(
            source_context(Some(Path::new("build.cantera")), true, false),
            SourceContext::VoxelBuild
        );
        assert_eq!(source_context(None, true, false), SourceContext::VoxelBuild);
    }
}

use crate::app::*;
use crate::i18n::Locale;
use crate::jobs::Job;
use crate::panels::agent::{link_state, link_text, GUIDE, MCP_CONFIG};
use crate::panels::entity::{error_text as entity_error_text, EntityDialog, EntityKind};
use crate::panels::paste::{MirrorPick, PasteTarget, RotatePick};
use crate::panels::render_dialog::ViewPick;
use crate::panels::shapes::{shape_edit, ShapeKind};
use crate::panels::terrain::TerrainTab;
use crate::panels::world_tools::weather_edit;
use crate::state::error_message;
use crate::theme;
use crate::tools::Tool;
use crate::ui_kit;
use crate::world_ops;
use cantera_core::format_count;
use cantera_render::Side;
use cantera_world::{Axis, PasteMode, RoofKind, Template};
use cantera_world::{EditedWorld, IBox, MAX_MOSS_RADIUS};
use eframe::egui::{self, Sense};
use glam::IVec3;
use std::path::PathBuf;
use std::sync::Arc;

impl CanteraApp {
    pub(crate) fn first_run_window(&mut self, ctx: &egui::Context) {
        let Some(candidates) = self.first_run.as_mut() else {
            return;
        };
        let s = self.locale.strings();
        let mut done = None;
        let pal = self.theme.palette();
        egui::Window::new(s.game_textures_title)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), Sense::hover());
                    ui_kit::paint_logo(ui.painter(), rect, pal.text, pal.accent);
                });
                ui.label(s.game_textures_desc);
                if candidates.is_empty() {
                    ui.weak(s.no_mc_found);
                } else {
                    ui.label(s.use_these_jars);
                    for (c, on) in candidates.iter_mut() {
                        ui.add_enabled_ui(c.usable, |ui| {
                            ui.checkbox(on, c.path.display().to_string())
                                .on_disabled_hover_text(s.no_textures_in_jar);
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui_kit::primary_button(ui, &pal, None, s.use_selected).clicked() {
                        done = Some(true);
                    }
                    if ui.button(s.keep_flat_colors).clicked() {
                        done = Some(false);
                    }
                });
            });
        if let Some(use_them) = done {
            if use_them {
                let chosen: Vec<PathBuf> = candidates
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(c, _)| c.path.clone())
                    .collect();
                for jar in chosen {
                    if !self.jars.contains(&jar) {
                        self.jars.push(jar);
                    }
                }
                self.load_textures();
            }
            self.first_run = None;
            self.first_run_done = true;
        }
    }

    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut textures_changed = false;
        let mut generate = false;
        let s = self.locale.strings();
        egui::Window::new(s.settings.trim_end_matches('…'))
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(s.language);
                    for loc in Locale::ALL {
                        ui.selectable_value(&mut self.locale, loc, loc.label());
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(s.appearance);
                    for mode in theme::ThemePreset::ALL {
                        let label = match mode {
                            theme::ThemePreset::WarmDark => s.theme_dark,
                            theme::ThemePreset::CreamLight => s.theme_light,
                            theme::ThemePreset::CoolSlate => s.theme_cool_slate,
                            theme::ThemePreset::OledBlack => s.theme_oled_black,
                            theme::ThemePreset::SandLight => s.theme_sand_light,
                        };
                        let pal = mode.palette_with(self.accent, self.card_opacity);
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
                        ui.painter().rect_filled(r, 4, pal.panel_base);
                        ui.painter().rect_stroke(
                            r,
                            4,
                            (
                                if self.theme == mode { 2.0 } else { 1.0 },
                                if self.theme == mode {
                                    pal.accent
                                } else {
                                    pal.border
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        if resp.on_hover_text(label).clicked() {
                            self.theme = mode;
                        }
                        ui.selectable_value(&mut self.theme, mode, label);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(s.accent_label);
                    for accent in theme::AccentPreset::ALL {
                        let label = match accent {
                            theme::AccentPreset::Terracotta => s.accent_terracotta,
                            theme::AccentPreset::Emerald => s.accent_emerald,
                            theme::AccentPreset::Amber => s.accent_amber,
                            theme::AccentPreset::Cobalt => s.accent_cobalt,
                            theme::AccentPreset::Coral => s.accent_coral,
                        };
                        let (fill, _, _) = accent.colors();
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
                        ui.painter().rect_filled(r, 9, fill);
                        if self.accent == accent {
                            ui.painter().rect_stroke(
                                r.expand(2.0),
                                11,
                                (1.5, self.pal().text),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if resp.on_hover_text(label).clicked() {
                            self.accent = accent;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(s.card_opacity_label);
                    let mut pct = (self.card_opacity * 100.0).round() as u32;
                    if ui
                        .add(egui::Slider::new(&mut pct, 88..=96).suffix("%"))
                        .changed()
                    {
                        self.card_opacity = (pct as f32 / 100.0).clamp(0.88, 0.96);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(s.ui_scale);
                    let mut pct = (self.ui_scale * 100.0).round() as u32;
                    if ui
                        .add(
                            egui::Slider::new(&mut pct, 80..=150)
                                .step_by(5.0)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        self.ui_scale = theme::clamp_scale(pct as f32 / 100.0);
                    }
                    if (self.ui_scale - 1.0).abs() > 0.01 && ui.small_button(s.reset_btn).clicked()
                    {
                        self.ui_scale = 1.0;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(s.density_label);
                    for d in theme::Density::ALL {
                        let label = match d {
                            theme::Density::Compact => s.density_compact,
                            theme::Density::Normal => s.density_normal,
                            theme::Density::Comfortable => s.density_comfortable,
                        };
                        ui.selectable_value(&mut self.density, d, label);
                    }
                });
                ui.separator();
                ui.heading(s.textures_heading);
                ui.weak(s.textures_hint);
                let mut remove = None;
                for (i, jar) in self.jars.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button(s.remove_btn).clicked() {
                            remove = Some(i);
                        }
                        ui.label(jar.display().to_string());
                    });
                }
                if let Some(i) = remove {
                    self.jars.remove(i);
                    textures_changed = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(s.add_jar).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Minecraft client jar", &["jar"])
                            .pick_file()
                        {
                            if !self.jars.contains(&p) {
                                self.jars.push(p);
                                textures_changed = true;
                            }
                        }
                    }
                    if ui.button(s.find_minecraft).clicked() {
                        self.first_run = Some(Self::detected_jars());
                    }
                });

                ui.separator();
                ui.heading(s.resource_packs_heading);
                ui.weak(s.resource_packs_hint);
                let mut action = None;
                let count = self.packs.len();
                for (i, pack) in self.packs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button(s.remove_btn).clicked() {
                            action = Some((i, 0));
                        }
                        if ui
                            .add_enabled(i > 0, egui::Button::new(s.up_btn).small())
                            .clicked()
                        {
                            action = Some((i, 1));
                        }
                        if ui
                            .add_enabled(i + 1 < count, egui::Button::new(s.down_btn).small())
                            .clicked()
                        {
                            action = Some((i, 2));
                        }
                        ui.label(pack.display().to_string());
                    });
                }
                match action {
                    Some((i, 0)) => {
                        self.packs.remove(i);
                        textures_changed = true;
                    }
                    Some((i, 1)) => {
                        self.packs.swap(i, i - 1);
                        textures_changed = true;
                    }
                    Some((i, _)) => {
                        self.packs.swap(i, i + 1);
                        textures_changed = true;
                    }
                    None => {}
                }
                if ui.button(s.add_resource_pack).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Resource pack", &["zip"])
                        .pick_file()
                    {
                        self.packs.push(p);
                        textures_changed = true;
                    }
                }
                if let Some(e) = &self.settings_error {
                    ui.colored_label(self.theme.palette().danger, e);
                }

                ui.separator();
                ui.heading(s.color_table_heading);
                let current = self
                    .project
                    .grid
                    .colors
                    .as_deref()
                    .map_or_else(|| s.bundled.to_string(), file_name);
                ui.label(format!("{}: {current}", s.in_use_label));
                ui.horizontal(|ui| {
                    let can = !self.jars.is_empty() && !self.building_colors;
                    if ui
                        .add_enabled(can, egui::Button::new(s.generate_from_jars))
                        .on_hover_text(s.generate_from_jars_hint)
                        .clicked()
                    {
                        generate = true;
                    }
                    if self.building_colors {
                        ui.spinner();
                    }
                });

                ui.separator();
                ui.heading(s.python_heading);
                let py_label = self
                    .python
                    .as_deref()
                    .map_or_else(|| s.auto_detect.to_string(), |p| p.display().to_string());
                ui.label(format!("{}: {py_label}", s.in_use_label));
                ui.horizontal(|ui| {
                    if ui.button(s.browse_btn).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            self.python = Some(p);
                        }
                    }
                    if self.python.is_some() && ui.button(s.auto_detect).clicked() {
                        self.python = None;
                    }
                });
            });
        if textures_changed {
            self.settings_error = None;
            self.load_textures();
            if self.jars.is_empty() {
                self.rebuild_atlas(ctx);
                self.remesh_all();
            }
        }
        if generate {
            if let Some(output) = rfd::FileDialog::new()
                .add_filter("Color table", &["json"])
                .set_file_name("colors.json")
                .save_file()
            {
                self.building_colors = true;
                self.colors_gen = self.worker.submit(Job::BuildColors {
                    jars: self.jars.clone(),
                    packs: self.packs.clone(),
                    output,
                });
            }
        }
        self.show_settings = open;
    }

    /// *Save picture…*: the views of the agents' `render` tool.
    pub(crate) fn render_window(&mut self, ctx: &egui::Context) {
        if !self.picture.open {
            return;
        }
        let s = self.locale.strings();
        let mut open = true;
        let mut save = false;
        let has_selection = self.selection.is_some();
        let has_report = self.check.current_report(self.project.revision).is_some();
        if !has_report {
            self.picture.highlight = false;
        }
        egui::Window::new(s.save_picture.trim_end_matches('…'))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size([260.0, 220.0])
            .show(ctx, |ui| {
                let d = &mut self.picture;
                ui.horizontal_wrapped(|ui| {
                    for (v, name) in [
                        (ViewPick::Iso, s.view_iso),
                        (ViewPick::Top, s.view_top),
                        (ViewPick::Side, s.view_side),
                        (ViewPick::Slice, s.slice),
                        (ViewPick::Camera, s.view_camera),
                    ] {
                        ui.selectable_value(&mut d.view, v, name);
                    }
                });
                match d.view {
                    ViewPick::Iso => {
                        ui.horizontal(|ui| {
                            for (c, name) in ["NE", "SE", "SW", "NW"].into_iter().enumerate() {
                                ui.selectable_value(&mut d.corner, c as u8, name);
                            }
                        });
                    }
                    ViewPick::Side => {
                        ui.horizontal(|ui| {
                            for (side, name) in [
                                (Side::North, "N"),
                                (Side::South, "S"),
                                (Side::East, "E"),
                                (Side::West, "W"),
                            ] {
                                ui.selectable_value(&mut d.side, side, name);
                            }
                        });
                    }
                    ViewPick::Slice => {
                        ui.horizontal(|ui| {
                            ui.label("y");
                            ui.add(egui::DragValue::new(&mut d.slice_y));
                        });
                    }
                    ViewPick::Top | ViewPick::Camera => {}
                }
                ui.horizontal(|ui| {
                    ui.label(s.picture_size);
                    ui.add(egui::DragValue::new(&mut d.size[0]).range(16..=8192));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut d.size[1]).range(16..=8192));
                });
                ui.checkbox(&mut d.grid, s.picture_grid);
                ui.add_enabled(
                    has_report,
                    egui::Checkbox::new(&mut d.highlight, s.picture_highlight),
                );
                ui.add_enabled(
                    has_selection,
                    egui::Checkbox::new(&mut d.use_selection, s.only_selection),
                );
                ui.separator();
                save = ui.button(s.save_picture).clicked();
            });
        self.picture.open = open && !save;
        if save {
            self.save_picture();
        }
    }

    /// *Shape…*: a solid, roof or arch built from the selection.
    pub(crate) fn shape_window(&mut self, ctx: &egui::Context) {
        let s = self.locale.strings();
        let (danger, has_sel) = (self.pal().danger, self.selection.is_some());
        let active = self.active.clone();
        let Some(d) = self.shape.as_mut() else {
            return;
        };
        let mut open = true;
        let mut build = false;
        egui::Window::new(s.shape.trim_end_matches('…'))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size([300.0, 260.0])
            .show(ctx, |ui| {
                let names = [
                    s.shape_box,
                    s.shape_sphere,
                    s.shape_cylinder,
                    s.shape_dome,
                    s.shape_torus,
                    s.shape_roof,
                    s.shape_arch,
                    s.shape_sweep,
                ];
                ui.horizontal_wrapped(|ui| {
                    for (k, name) in ShapeKind::all().into_iter().zip(names) {
                        if ui.selectable_label(d.kind.same_kind(&k), name).clicked()
                            && !d.kind.same_kind(&k)
                        {
                            d.kind = k;
                        }
                    }
                });
                let axis_row = |ui: &mut egui::Ui, axis: &mut Axis| {
                    ui.horizontal(|ui| {
                        ui.label(s.shape_axis);
                        for (a, n) in [(Axis::X, "X"), (Axis::Y, "Y"), (Axis::Z, "Z")] {
                            ui.selectable_value(axis, a, n);
                        }
                    });
                };
                match &mut d.kind {
                    ShapeKind::Box { hollow } | ShapeKind::Dome { hollow } => {
                        ui.checkbox(hollow, s.shape_hollow);
                    }
                    ShapeKind::Sphere => {}
                    ShapeKind::Cylinder { axis } => axis_row(ui, axis),
                    ShapeKind::Torus { minor, axis } => {
                        axis_row(ui, axis);
                        ui.horizontal(|ui| {
                            ui.label(s.shape_ring);
                            ui.add(egui::DragValue::new(minor).range(0.5..=64.0).speed(0.1));
                        });
                    }
                    ShapeKind::Roof {
                        kind,
                        stairs,
                        slab,
                        full,
                    } => {
                        ui.horizontal(|ui| {
                            for (k, n) in [
                                (RoofKind::Gable, s.roof_gable),
                                (RoofKind::Hip, s.roof_hip),
                                (RoofKind::Cone, s.roof_cone),
                            ] {
                                ui.selectable_value(kind, k, n);
                            }
                        });
                        egui::Grid::new("roof_blocks")
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label(s.roof_stairs);
                                ui.text_edit_singleline(stairs);
                                ui.end_row();
                                ui.label(s.roof_slab);
                                ui.text_edit_singleline(slab);
                                ui.end_row();
                                let mut on = full.is_some();
                                if ui.checkbox(&mut on, s.roof_ends).changed() {
                                    *full = on.then(|| "oak_planks".to_owned());
                                }
                                if let Some(f) = full {
                                    ui.text_edit_singleline(f);
                                }
                                ui.end_row();
                            });
                    }
                    ShapeKind::Arch { rise, thickness } => {
                        ui.horizontal(|ui| {
                            ui.label(s.arch_rise);
                            ui.add(egui::DragValue::new(rise).range(0..=64));
                            ui.label(s.arch_thickness);
                            ui.add(egui::DragValue::new(thickness).range(1..=16));
                        });
                        ui.weak(s.arch_hint);
                    }
                    ShapeKind::Sweep {
                        points,
                        radius,
                        curve,
                        spacing,
                    } => {
                        ui.horizontal(|ui| {
                            ui.label(s.sweep_radius);
                            ui.add(egui::DragValue::new(radius).range(0.0..=32.0).speed(0.1));
                        });
                        ui.horizontal(|ui| {
                            ui.label(s.sweep_curve);
                            ui.selectable_value(
                                curve,
                                cantera_world::CurveKind::CatmullRom,
                                "Catmull–Rom",
                            );
                            ui.selectable_value(curve, cantera_world::CurveKind::Bezier, "Bézier");
                            ui.selectable_value(
                                curve,
                                cantera_world::CurveKind::Polyline,
                                s.sweep_polyline,
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(s.sweep_spacing);
                            ui.add(egui::DragValue::new(spacing).range(0.1..=100.0).speed(0.1));
                        });
                        let mut remove = None;
                        for (i, point) in points.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("{}", i + 1));
                                ui.add(egui::DragValue::new(&mut point.x));
                                ui.add(egui::DragValue::new(&mut point.y));
                                ui.add(egui::DragValue::new(&mut point.z));
                                if ui.button(s.entity_remove).clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                        if let Some(i) = remove {
                            points.remove(i);
                        }
                        if ui.button(s.entity_add).clicked() {
                            points.push(points.last().copied().unwrap_or(IVec3::ZERO));
                        }
                        if ui.button(s.sweep_selection).clicked() {
                            if let Some(sel) = self.selection {
                                *points = vec![sel.a, sel.b];
                            }
                        }
                    }
                }
                if !matches!(d.kind, ShapeKind::Roof { .. }) {
                    ui.separator();
                    ui.label(s.pattern);
                    let mut remove = None;
                    for (i, (name, w)) in d.pattern.entries.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(name).desired_width(180.0));
                            ui.add(egui::DragValue::new(w).range(0..=100));
                            if ui.small_button("✕").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        d.pattern.entries.remove(i);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(s.pattern_add).clicked() {
                            let name = active.clone().unwrap_or_else(|| "minecraft:stone".into());
                            d.pattern.entries.push((name, 1));
                        }
                        if d.pattern.entries.len() > 1 {
                            ui.label(s.seed);
                            ui.add(egui::DragValue::new(&mut d.pattern.seed));
                        }
                    });
                }
                if let Some(e) = &d.error {
                    ui.colored_label(danger, e);
                }
                ui.separator();
                if !has_sel {
                    ui.weak(s.shape_need_selection);
                }
                build = ui
                    .add_enabled(has_sel, egui::Button::new(s.shape_build))
                    .clicked();
            });
        if !open {
            self.shape = None;
            return;
        }
        if !build {
            return;
        }
        let (Some(world), Some(sel)) = (&self.project.world, self.selection) else {
            return;
        };
        let result = d
            .pattern
            .to_pattern()
            .and_then(|pat| shape_edit(world, sel, &d.kind, &pat));
        match result {
            Ok(edit) => {
                d.error = None;
                self.apply_edit(edit);
            }
            Err(e) => d.error = error_message(&e),
        }
    }

    pub(crate) fn entity_window(&mut self, ctx: &egui::Context) {
        let s = self.locale.strings();
        let pal = self.pal();
        if self.entity_dialog.is_none() {
            return;
        }
        let kind = self.entity_dialog.as_ref().unwrap().kind;
        let title = match kind {
            EntityKind::Sign => s.entity_sign,
            EntityKind::Chest => s.entity_chest,
            EntityKind::Barrel => s.entity_barrel,
            EntityKind::Banner => s.entity_banner,
        };
        let mut open = true;
        let mut apply = false;
        let mut new_chest_item = String::new();
        egui::Window::new(title.trim_end_matches('…'))
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                let Some(d) = self.entity_dialog.as_mut() else {
                    return;
                };
                match d.kind {
                    EntityKind::Sign => {
                        crate::ui::entity_editors::wysiwyg_sign_canvas(
                            ui,
                            &mut d.lines,
                            &d.color,
                            d.glow,
                        );
                        ui.checkbox(&mut d.glow, s.entity_glow);
                    }
                    EntityKind::Chest | EntityKind::Barrel => {
                        let mut bf = crate::ui::block_field::BlockFieldCtx {
                            ctx,
                            pal: &pal,
                            s,
                            thumbs: &mut self.thumbs,
                            catalog: &mut self.catalog,
                            active_eyedropper_field: &mut self.eyedropper_field,
                        };
                        crate::ui::entity_editors::chest_grid_ui(
                            ui,
                            &pal,
                            s,
                            &mut d.items,
                            &mut new_chest_item,
                            &mut bf,
                        );
                        d.item_origins.resize(d.items.len(), None);
                    }
                    EntityKind::Banner => {
                        Self::banner_editor_ui(ui, ctx, d, &mut self.banner_preview, s);
                    }
                }
                let Some(d) = self.entity_dialog.as_mut() else {
                    return;
                };
                if d.kind == EntityKind::Sign {
                    ui.horizontal(|ui| {
                        ui.label(s.entity_color);
                        egui::ComboBox::from_id_salt("entity_color")
                            .selected_text(d.color.as_str())
                            .show_ui(ui, |ui| {
                                for dye in cantera_world::DYES {
                                    ui.selectable_value(&mut d.color, dye.to_string(), dye);
                                }
                            });
                    });
                }
                if let Some(error) = &d.error {
                    ui.colored_label(egui::Color32::RED, error);
                }
                apply = ui.button(s.apply).clicked();
            });
        if !open {
            self.entity_dialog = None;
            return;
        }
        if apply {
            if let Some(world) = &self.project.world {
                let version = self.project.mc.map_or(i32::MAX, |mc| mc.data_version);
                if let Some(d) = self.entity_dialog.as_mut() {
                    match d.edit(world, version) {
                        Ok(edit) => {
                            self.entity_dialog = None;
                            self.apply_edit(edit);
                        }
                        Err(e) => {
                            d.error = Some(entity_error_text(&e, s));
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn banner_editor_ui(
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        d: &mut EntityDialog,
        preview: &mut crate::panels::banner_preview::BannerPreviewCache,
        s: &crate::i18n::Strings,
    ) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let tex = preview.live_texture(ctx, &d.color, &d.patterns);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.add(
                        egui::Image::new((tex.id(), egui::vec2(100.0, 200.0)))
                            .sense(egui::Sense::hover()),
                    );
                });
                ui.horizontal(|ui| {
                    ui.weak(format!(
                        "{}: {}/{}",
                        s.banner_layers,
                        d.patterns.len(),
                        cantera_world::MAX_PATTERNS
                    ));
                    if !d.patterns.is_empty() && ui.small_button(s.banner_clear).clicked() {
                        d.clear_patterns();
                    }
                });
            });

            ui.separator();

            ui.vertical(|ui| {
                ui.label(s.banner_base_color);
                Self::dye_swatches(ui, &mut d.color);
                ui.add_space(4.0);

                if !d.patterns.is_empty() {
                    ui.label(s.banner_layers);
                    let mut remove = None;
                    let mut move_op = None;
                    let len = d.patterns.len();
                    egui::ScrollArea::vertical()
                        .id_salt("banner_layers_scroll")
                        .show(ui, |ui| {
                            for (i, (pattern, color)) in d.patterns.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.weak(format!("{}.", i + 1));
                                    ui.label(pattern.as_str());
                                    egui::ComboBox::from_id_salt(("pattern_color", i))
                                        .width(96.0)
                                        .selected_text(color.as_str())
                                        .show_ui(ui, |ui| {
                                            for dye in cantera_world::DYES {
                                                ui.selectable_value(color, dye.to_string(), dye);
                                            }
                                        });
                                    if ui
                                        .add_enabled(i > 0, egui::Button::new("↑").small())
                                        .clicked()
                                    {
                                        move_op = Some((i, i - 1));
                                    }
                                    if ui
                                        .add_enabled(i + 1 < len, egui::Button::new("↓").small())
                                        .clicked()
                                    {
                                        move_op = Some((i, i + 1));
                                    }
                                    if ui.small_button("×").clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                        });
                    if let Some((from, to)) = move_op {
                        d.move_pattern(from, to);
                    }
                    if let Some(i) = remove {
                        d.remove_pattern(i);
                    }
                    ui.add_space(4.0);
                }

                let can_add = d.patterns.len() < cantera_world::MAX_PATTERNS;
                ui.label(s.banner_add_pattern);
                Self::dye_swatches(ui, &mut d.new_pattern_color);
                ui.add_space(4.0);

                let thumbs = preview.pattern_thumbnails(ctx);
                egui::ScrollArea::vertical()
                    .id_salt("banner_pattern_grid")
                    .max_height(176.0)
                    .show(ui, |ui| {
                        ui.add_enabled_ui(can_add, |ui| {
                            egui::Grid::new("banner_patterns_palette")
                                .spacing(egui::vec2(4.0, 4.0))
                                .show(ui, |ui| {
                                    for (idx, (name, tex)) in thumbs.iter().enumerate() {
                                        let btn =
                                            egui::Button::image((tex.id(), egui::vec2(22.0, 44.0)));
                                        if ui.add(btn).on_hover_text(*name).clicked() {
                                            d.add_pattern(name);
                                        }
                                        if idx % 8 == 7 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                    });
            });
        });
    }

    pub(crate) fn dye_swatches(ui: &mut egui::Ui, selected: &mut String) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for dye in cantera_world::DYES {
                let c = crate::panels::banner_preview::dye_color32(dye);
                let active = *selected == dye;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 2.0, c);
                let stroke = if active {
                    egui::Stroke::new(2.0, ui.visuals().strong_text_color())
                } else {
                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
                };
                ui.painter()
                    .rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Outside);
                if response.on_hover_text(dye).clicked() {
                    *selected = dye.to_string();
                }
            }
        });
    }

    pub(crate) fn weather_window(&mut self, ctx: &egui::Context) {
        if !self.weather.open {
            return;
        }
        let s = self.locale.strings();
        let mut open = true;
        let mut apply = false;
        egui::Window::new(s.weather.trim_end_matches('…'))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size([260.0, 200.0])
            .show(ctx, |ui| {
                let d = &mut self.weather;
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.snow_on, s.weather_snow);
                    ui.add_enabled(d.snow_on, egui::DragValue::new(&mut d.snow_above));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.moss_on, s.weather_moss);
                    ui.add_enabled(
                        d.moss_on,
                        egui::DragValue::new(&mut d.moss_near_water).range(0..=MAX_MOSS_RADIUS),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(s.weather_wear);
                    ui.add(egui::Slider::new(&mut d.wear, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label(s.seed);
                    ui.add(egui::DragValue::new(&mut d.seed));
                });
                ui.weak(s.tools_region_hint);
                ui.separator();
                apply = ui.button(s.apply).clicked();
            });
        self.weather.open = open && !apply;
        if !apply {
            return;
        }
        let Some(world) = &self.project.world else {
            return;
        };
        let Some(region) = world_ops::tool_region(self.selection, world) else {
            return;
        };
        match weather_edit(world, region, &self.weather.options()) {
            Ok((edit, n)) => {
                self.apply_edit(edit);
                self.status_note = Some(format!("{n} {}", s.blocks_changed));
            }
            Err(e) => self.project.error = error_message(&e),
        }
    }

    /// *Terrain…*: generation runs on its own lane; the other tabs act on
    /// the selection, or on the whole build without one.
    pub(crate) fn terrain_window(&mut self, ctx: &egui::Context) {
        let s = self.locale.strings();
        let (danger, shaping, sel) = (self.pal().danger, self.shaping, self.selection);
        let Some(d) = self.terrain.as_mut() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        egui::Window::new(s.terrain.trim_end_matches('…'))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size([320.0, 280.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (t, name) in [
                        (TerrainTab::Generate, s.terrain_generate),
                        (TerrainTab::Smooth, s.terrain_smooth),
                        (TerrainTab::Erode, s.terrain_erode),
                        (TerrainTab::Overlay, s.terrain_overlay),
                    ] {
                        ui.selectable_value(&mut d.tab, t, name);
                    }
                });
                ui.separator();
                let p = &mut d.params;
                egui::Grid::new("terrain_params")
                    .num_columns(2)
                    .show(ui, |ui| match d.tab {
                        TerrainTab::Generate => {
                            ui.label(s.terrain_size);
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut p.size[0]).range(1..=2048));
                                ui.add(egui::DragValue::new(&mut p.size[1]).range(1..=2048));
                            });
                            ui.end_row();
                            ui.label(s.terrain_origin);
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut p.origin.x).prefix("x "));
                                ui.add(egui::DragValue::new(&mut p.origin.y).prefix("y "));
                                ui.add(egui::DragValue::new(&mut p.origin.z).prefix("z "));
                                if let Some(sel) = sel {
                                    if ui.button(s.terrain_from_selection).clicked() {
                                        let (lo, hi) = (sel.min(), sel.max());
                                        p.origin = lo;
                                        p.size =
                                            [(hi.x - lo.x + 1) as u32, (hi.z - lo.z + 1) as u32];
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label(s.seed);
                            ui.add(egui::DragValue::new(&mut p.noise.seed));
                            ui.end_row();
                            ui.label(s.terrain_scale);
                            ui.add(egui::DragValue::new(&mut p.noise.scale).range(1.0..=4096.0));
                            ui.end_row();
                            ui.label(s.terrain_octaves);
                            ui.add(egui::DragValue::new(&mut p.noise.octaves).range(1..=10));
                            ui.end_row();
                            ui.label(s.terrain_base);
                            ui.add(egui::DragValue::new(&mut p.base));
                            ui.end_row();
                            ui.label(s.terrain_amplitude);
                            ui.add(egui::DragValue::new(&mut p.amplitude).range(0.0..=256.0));
                            ui.end_row();
                            for (label, editor) in [
                                (s.terrain_top, &mut p.top),
                                (s.terrain_fill, &mut p.fill),
                                (s.terrain_deep, &mut p.deep),
                            ] {
                                ui.label(label);
                                ui.vertical(|ui| {
                                    let mut remove = None;
                                    for (i, (name, weight)) in editor.entries.iter_mut().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(name)
                                                    .desired_width(150.0),
                                            );
                                            ui.add(egui::DragValue::new(weight).range(0..=100));
                                            if ui.small_button("✕").clicked() {
                                                remove = Some(i);
                                            }
                                        });
                                    }
                                    if let Some(i) = remove {
                                        editor.entries.remove(i);
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.button(s.pattern_add).clicked() {
                                            editor.entries.push(("stone".into(), 1));
                                        }
                                        if editor.entries.len() > 1 {
                                            ui.label(s.seed);
                                            ui.add(egui::DragValue::new(&mut editor.seed));
                                        }
                                    });
                                });
                                ui.end_row();
                            }
                            ui.checkbox(&mut d.water, s.terrain_water);
                            ui.add_enabled(d.water, egui::DragValue::new(&mut d.water_level));
                            ui.end_row();
                            ui.label("");
                            ui.checkbox(&mut p.clear_above, s.terrain_clear_above);
                            ui.end_row();
                        }
                        TerrainTab::Smooth => {
                            ui.label(s.terrain_iterations);
                            ui.add(egui::DragValue::new(&mut d.iterations).range(1..=50));
                            ui.end_row();
                        }
                        TerrainTab::Erode => {
                            ui.label(s.terrain_iterations);
                            ui.add(egui::DragValue::new(&mut d.iterations).range(1..=50));
                            ui.end_row();
                            ui.label(s.terrain_talus);
                            ui.add(
                                egui::DragValue::new(&mut d.talus)
                                    .range(0.1..=8.0)
                                    .speed(0.05),
                            );
                            ui.end_row();
                        }
                        TerrainTab::Overlay => {
                            ui.label(s.terrain_block);
                            ui.text_edit_singleline(&mut d.block);
                            ui.end_row();
                            ui.label(s.terrain_depth);
                            ui.add(egui::DragValue::new(&mut d.depth).range(1..=16));
                            ui.end_row();
                        }
                    });
                if d.tab != TerrainTab::Generate {
                    ui.weak(s.terrain_region_hint);
                }
                if let Some(e) = &d.error {
                    ui.colored_label(danger, e);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    apply = ui
                        .add_enabled(!shaping, egui::Button::new(s.terrain_apply))
                        .clicked();
                    if shaping {
                        ui.spinner();
                        ui.weak(s.terrain_working);
                    }
                });
            });
        if !open {
            self.terrain = None;
            return;
        }
        if apply {
            self.start_terrain();
        }
    }

    /// The *Path* tool's settings and the points clicked so far.
    pub(crate) fn road_window(&mut self, ctx: &egui::Context) {
        if self.tool != Tool::Path {
            return;
        }
        let s = self.locale.strings();
        let (danger, shaping) = (self.pal().danger, self.shaping);
        let points = self.path_points.len();
        let (mut build, mut clear) = (false, false);
        let error = self.road_error.clone();
        let r = &mut self.road;
        egui::Window::new(s.road)
            .collapsible(true)
            .resizable(true)
            .min_size([260.0, 220.0])
            .show(ctx, |ui| {
                ui.weak(s.road_hint);
                egui::Grid::new("road_params")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(s.road_width);
                        ui.add(egui::DragValue::new(&mut r.width).range(1..=32));
                        ui.end_row();
                        ui.label(s.terrain_block);
                        ui.text_edit_singleline(&mut r.block);
                        ui.end_row();
                        let mut smart = r.max_slope.is_some();
                        ui.checkbox(&mut smart, s.road_smart);
                        ui.end_row();
                        r.max_slope = smart.then_some(r.max_slope.unwrap_or(1));
                        if let Some(slope) = r.max_slope.as_mut() {
                            ui.label(s.road_max_slope);
                            ui.add(egui::DragValue::new(slope).range(1..=8));
                            ui.end_row();
                            ui.label(s.road_max_cut);
                            ui.add(egui::DragValue::new(&mut r.max_cut).range(0..=8));
                            ui.end_row();
                            let mut slab = r.slab.is_some();
                            ui.checkbox(&mut slab, s.road_slab);
                            if slab {
                                let name = r.slab.get_or_insert_with(|| "stone_brick_slab".into());
                                ui.text_edit_singleline(name);
                            } else {
                                r.slab = None;
                            }
                            ui.end_row();
                            ui.checkbox(&mut r.bridge, s.road_bridge);
                            ui.end_row();
                        }
                    });
                if let Some(e) = &error {
                    ui.colored_label(danger, e);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(format!("{} {points}", s.road_points));
                    build = ui
                        .add_enabled(!shaping && points >= 2, egui::Button::new(s.road_build))
                        .clicked();
                    clear = ui
                        .add_enabled(points > 0, egui::Button::new(s.road_clear))
                        .clicked();
                    if shaping {
                        ui.spinner();
                    }
                });
            });
        if clear {
            self.path_points.clear();
        }
        if build {
            self.start_road();
        }
    }

    /// The *Paste* tool's template, turn, mirror, mode and scatter.
    pub(crate) fn paste_window(&mut self, ctx: &egui::Context) {
        if self.tool != Tool::Paste {
            return;
        }
        let s = self.locale.strings();
        let (danger, shaping, sel) = (self.pal().danger, self.shaping, self.selection);
        let (mut load, mut copy, mut scatter, mut many) = (false, false, false, false);
        let d = &mut self.paste;
        egui::Window::new(s.paste)
            .collapsible(true)
            .resizable(true)
            .min_size([280.0, 240.0])
            .show(ctx, |ui| {
                match &d.template {
                    Some((name, t)) => {
                        let size = t.bounds().size();
                        ui.strong(format!("{name} · {}×{}×{}", size.x, size.y, size.z));
                    }
                    None => {
                        ui.weak(s.paste_none);
                    }
                }
                ui.horizontal(|ui| {
                    load = ui.button(s.paste_load).clicked();
                    copy = ui
                        .add_enabled(sel.is_some(), egui::Button::new(s.paste_from_selection))
                        .clicked();
                });
                ui.separator();
                egui::Grid::new("paste_params")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(s.paste_rotate);
                        ui.horizontal(|ui| {
                            for deg in [0, 90, 180, 270] {
                                ui.selectable_value(
                                    &mut d.rotate,
                                    RotatePick::Fixed(deg),
                                    format!("{deg}°"),
                                );
                            }
                            ui.selectable_value(&mut d.rotate, RotatePick::Random, s.paste_random);
                            ui.selectable_value(
                                &mut d.rotate,
                                RotatePick::PerPoint,
                                s.paste_per_point,
                            );
                        });
                        ui.end_row();
                        ui.label(s.paste_mirror);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut d.mirror, MirrorPick::None, s.paste_no_mirror);
                            ui.selectable_value(&mut d.mirror, MirrorPick::X, "X");
                            ui.selectable_value(&mut d.mirror, MirrorPick::Z, "Z");
                            ui.selectable_value(&mut d.mirror, MirrorPick::Xz, "XZ");
                            ui.selectable_value(&mut d.mirror, MirrorPick::Random, s.paste_random);
                        });
                        ui.end_row();
                        ui.label(s.paste_mode);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut d.mode, PasteMode::Replace, s.paste_replace);
                            ui.selectable_value(
                                &mut d.mode,
                                PasteMode::IgnoreAir,
                                s.paste_ignore_air,
                            );
                            ui.selectable_value(&mut d.mode, PasteMode::OnlyAir, s.paste_only_air);
                        });
                        ui.end_row();
                        ui.label(s.seed);
                        ui.add(egui::DragValue::new(&mut d.seed));
                        ui.end_row();
                    });
                ui.weak(s.paste_hint);
                ui.separator();
                ui.strong(s.paste_points);
                let mut remove = None;
                for (i, point) in d.points.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut point.x));
                        ui.add(egui::DragValue::new(&mut point.y));
                        ui.add(egui::DragValue::new(&mut point.z));
                        if d.rotate == RotatePick::PerPoint {
                            egui::ComboBox::from_id_salt(("paste_angle", i))
                                .selected_text(format!("{}°", d.angles[i]))
                                .show_ui(ui, |ui| {
                                    for deg in [0, 90, 180, 270] {
                                        ui.selectable_value(
                                            &mut d.angles[i],
                                            deg,
                                            format!("{deg}°"),
                                        );
                                    }
                                });
                        }
                        if ui.button(s.entity_remove).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    d.points.remove(i);
                    d.angles.remove(i);
                }
                ui.horizontal(|ui| {
                    if ui.button(s.entity_add).clicked() {
                        d.points
                            .push(d.points.last().copied().unwrap_or(IVec3::ZERO));
                        d.angles.push(0);
                    }
                    many = ui
                        .add_enabled(
                            !shaping && d.template.is_some() && !d.points.is_empty(),
                            egui::Button::new(s.paste_many),
                        )
                        .clicked();
                });
                ui.separator();
                ui.strong(s.scatter);
                egui::Grid::new("scatter_params")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(s.scatter_count);
                        ui.add(egui::DragValue::new(&mut d.count).range(1..=1000));
                        ui.end_row();
                        ui.label(s.scatter_spacing);
                        ui.add(egui::DragValue::new(&mut d.min_dist).range(1.0..=256.0));
                        ui.end_row();
                    });
                ui.weak(s.scatter_hint);
                ui.horizontal(|ui| {
                    scatter = ui
                        .add_enabled(
                            !shaping && d.template.is_some(),
                            egui::Button::new(s.scatter),
                        )
                        .clicked();
                    if shaping {
                        ui.spinner();
                    }
                });
                if let Some(e) = &d.error {
                    ui.colored_label(danger, e);
                }
            });
        if load {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Structure", &["schem", "litematic", "nbt"])
                .pick_file()
            {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                match Template::load(&path, IVec3::ZERO) {
                    Ok(t) => {
                        self.paste.template = Some((name, Arc::new(t)));
                        self.paste.error = None;
                    }
                    Err(e) => self.paste.error = error_message(&e),
                }
            }
        }
        if let (true, Some(sel), Some(world)) = (copy, sel, self.project.world.as_ref()) {
            let region = IBox::new(sel.min(), sel.max());
            let t = world.materialize().copy_region(region, sel.min());
            self.paste.template = Some((s.paste_from_selection.into(), Arc::new(t)));
            self.paste.error = None;
        }
        if scatter {
            let region = self
                .project
                .world
                .as_ref()
                .and_then(|w| world_ops::tool_region(self.selection, w));
            if let Some(region) = region {
                self.start_paste(PasteTarget::Scatter(region));
            }
        }
        if many {
            self.start_paste(PasteTarget::Points(self.paste.points.clone()));
        }
    }

    /// *Agent*: the link, the MCP config, the guide, the hand edits an
    /// agent will be told about, and the console.
    pub(crate) fn agent_window(&mut self, ctx: &egui::Context) {
        if !self.agent.open {
            return;
        }
        let s = self.locale.strings();
        let link = link_state(self.live.as_ref());
        let edits = self
            .project
            .world
            .as_ref()
            .map(EditedWorld::reported_edits)
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new(s.agent)
            .open(&mut open)
            .resizable(true)
            .default_width(420.0)
            .min_size([300.0, 260.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(link_text(link, s));
                    if ui.button(s.agent_copy_mcp).clicked() {
                        ui.ctx().copy_text(MCP_CONFIG.to_owned());
                    }
                    if ui.button(s.agent_guide).clicked() {
                        self.agent.guide_open = true;
                    }
                });
                ui.separator();
                ui.label(format!("{} ({})", s.agent_edits, edits.len()));
                egui::ScrollArea::vertical()
                    .id_salt("agent_edits")
                    .max_height(100.0)
                    .show(ui, |ui| {
                        if edits.is_empty() {
                            ui.weak(s.agent_no_edits);
                        }
                        for (p, b) in edits.iter().take(1000) {
                            ui.monospace(format!("{} {} {} {}", p.x, p.y, p.z, b.name()));
                        }
                    });
                if !self.docked_console {
                    ui.separator();
                    self.python_console_body(ui);
                }
            });
        if !open {
            self.agent.open = false;
        }
    }

    pub(crate) fn python_console_body(&mut self, ui: &mut egui::Ui) {
        let s = self.locale.strings();
        let mut run = false;
        ui.horizontal(|ui| {
            ui.label(s.console);
            if ui.small_button("A-").clicked() {
                self.console_font_size =
                    crate::ui::toolbar::clamp_console_font_size(self.console_font_size - 1.0);
            }
            if ui.small_button("A+").clicked() {
                self.console_font_size =
                    crate::ui::toolbar::clamp_console_font_size(self.console_font_size + 1.0);
            }
            ui.weak(format!("{:.0} px", self.console_font_size));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dock_lbl = if self.docked_console {
                    s.undock_console
                } else {
                    s.dock_console
                };
                if ui.small_button(dock_lbl).clicked() {
                    self.docked_console = !self.docked_console;
                    if self.docked_console {
                        self.bottom_tab = BottomTab::Console;
                        self.layout.bottom_open = true;
                    }
                }
            });
        });

        let avail = ui.available_size();
        let edit_h = (avail.y - 32.0).max(96.0);
        let font = egui::FontId::monospace(self.console_font_size);
        let resp = ui.add_sized(
            [avail.x.max(120.0), edit_h],
            egui::TextEdit::multiline(&mut self.agent.code)
                .font(font)
                .code_editor()
                .hint_text("w.box((0, 0, 0), (4, 4, 4), \"stone\")"),
        );
        if resp.hovered() {
            let delta = ui.ctx().input(|i| {
                if i.modifiers.command {
                    i.smooth_scroll_delta.y
                } else {
                    0.0
                }
            });
            if delta.abs() > 0.1 {
                let step = if delta > 0.0 { 1.0 } else { -1.0 };
                self.console_font_size =
                    crate::ui::toolbar::clamp_console_font_size(self.console_font_size + step);
            }
        }
        ui.horizontal(|ui| {
            run = ui.button(s.console_run).clicked();
            ui.checkbox(&mut self.agent.reset, s.console_reset)
                .on_hover_text(s.console_reset_hint);
        });
        if run {
            self.run_console();
        }
    }

    pub(crate) fn guide_window(&mut self, ctx: &egui::Context) {
        if !self.agent.guide_open {
            return;
        }
        let s = self.locale.strings();
        let mut open = true;
        egui::Window::new(s.agent_guide)
            .open(&mut open)
            .default_size([560.0, 480.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(egui::RichText::new(GUIDE).monospace());
                });
            });
        self.agent.guide_open = open;
    }

    pub(crate) fn stats_window(&mut self, ctx: &egui::Context) {
        let Some(st) = &self.stats else {
            return;
        };
        let s = self.locale.strings();
        let mut open = true;
        let hex = format!("{:016x}", st.fingerprint);
        egui::Window::new(s.stats)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size([260.0, 180.0])
            .show(ctx, |ui| {
                egui::Grid::new("stats").num_columns(2).show(ui, |ui| {
                    ui.label(s.stats_blocks);
                    ui.label(format_count(st.blocks));
                    ui.end_row();
                    ui.label(s.stats_sections);
                    ui.label(format_count(st.sections as u64));
                    ui.end_row();
                    ui.label(s.stats_memory);
                    ui.label(format!(
                        "{:.1} MiB",
                        st.memory_bytes as f64 / (1024.0 * 1024.0)
                    ));
                    ui.end_row();
                    ui.label(s.stats_fingerprint);
                    ui.horizontal(|ui| {
                        ui.monospace(&hex);
                        if ui.small_button(s.copy).clicked() {
                            ui.ctx().copy_text(hex.clone());
                        }
                    });
                    ui.end_row();
                });
            });
        if !open {
            self.stats = None;
        }
    }

    pub(crate) fn warnings_window(&mut self, ctx: &egui::Context) {
        let s = self.locale.strings();
        let mut open = self.show_warnings;
        egui::Window::new(s.warnings_title)
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for w in &self.project.warnings {
                        ui.label(w.to_string());
                    }
                    for n in &self.project.notices {
                        ui.label(n);
                    }
                });
            });
        self.show_warnings = open;
    }

    pub(crate) fn confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else {
            return;
        };
        let s = self.locale.strings();
        let edits = confirm.edits;
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("confirm-discard")).show(ctx, |ui| {
            ui.heading(s.discard_edits_title);
            ui.label(format!("{} ({edits})", s.discard_prompt));
            ui.horizontal(|ui| {
                if ui.button(s.discard_btn).clicked() {
                    choice = Some(true);
                }
                if ui.button(s.cancel).clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => match self.confirm.take().and_then(|c| c.then) {
                Some(path) => self.open_project(path, true),
                None => self.request_convert(true),
            },
            Some(false) => {
                let was_opening = self.confirm.take().is_some_and(|c| c.then.is_some());
                if !was_opening {
                    (self.project.path, self.project.model) = self.committed.clone();
                    self.sync_size_widgets();
                }
            }
            None => {}
        }
    }
}

pub fn adaptive_columns(available_width: f32, cell_width: f32, spacing: f32) -> usize {
    if cell_width <= 0.0 {
        return 1;
    }
    (((available_width + spacing) / (cell_width + spacing)).floor() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_columns_scales_with_width() {
        assert_eq!(adaptive_columns(200.0, 40.0, 6.0), 4);
        assert_eq!(adaptive_columns(480.0, 40.0, 6.0), 10);
        assert_eq!(adaptive_columns(20.0, 40.0, 6.0), 1);
    }
}

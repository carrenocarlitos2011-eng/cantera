use crate::app::*;
use crate::panels::shapes::{preview_box, ShapeDialog};
use crate::theme::{self, Palette};
use crate::tools::{
    brush_targets, fill_selection, hollow_selection, outline_cells, replace_in_selection,
    viewport_accepts_pointer, Anchor, BrushShape, PlaneLock, StrokeSession, Tool, MAX_RADIUS,
};
use crate::ui_kit;
use crate::view::camera::{GizmoAxis, NavMode, ProjectionMode};
use crate::view::pick::{pick, Hit};
use crate::view::render::{screen_pos, AtmospherePreset, SceneCallback};
use cantera_world::BlockId;
use eframe::egui::{self, Color32, Rect, Sense};
use eframe::egui_wgpu;
use glam::{IVec3, Mat4, Vec2, Vec3};

impl CanteraApp {
    pub(crate) fn banners(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        if self.project.error.is_none() && !self.preview_limited {
            return;
        }
        let s = self.locale.strings();
        let mut dismiss = false;
        let pos = rect.center_bottom() - egui::vec2(0.0, 12.0);
        ui_kit::floating(
            ctx,
            "banners",
            pos,
            egui::Align2::CENTER_BOTTOM,
            rect,
            pal,
            |ui| {
                ui.set_max_width((rect.width() - 48.0).max(200.0));
                if let Some(msg) = &self.project.error {
                    egui::Frame::new()
                        .fill(pal.danger)
                        .corner_radius(6)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(pal.accent_text, msg);
                                dismiss = ui.small_button(s.dismiss).clicked();
                            });
                        });
                }
                if self.preview_limited {
                    ui.colored_label(pal.warning, s.preview_limited);
                }
            },
        );
        if dismiss {
            self.project.error = None;
        }
    }

    /// Brush and selection options floating as a single-row pill.
    pub(crate) fn options_pill(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        let brush = self.tool.uses_brush();
        let select = self.tool == Tool::Select || self.selection.is_some();
        if !brush && !select {
            return;
        }
        let mut span = pill_span(rect);
        if self.toolbar.dock == crate::settings::ToolbarDock::TopHorizontal {
            let offset = crate::ui::toolbar::toolbar_button_px(self.toolbar.size) + 20.0;
            span.min.y = (span.min.y + offset).min(span.max.y);
        }
        ui_kit::floating(
            ctx,
            "tool_options",
            span.center_top(),
            egui::Align2::CENTER_TOP,
            span,
            pal,
            |ui| {
                ui.set_max_width((span.width() - 14.0).max(0.0));
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.horizontal(|ui| {
                    if brush {
                        self.brush_row(ui);
                    }
                    if brush && select {
                        ui.separator();
                    }
                    if select {
                        self.selection_row(ui);
                    }
                });
            },
        );
    }

    pub(crate) fn brush_row(&mut self, ui: &mut egui::Ui) {
        let s = self.locale.strings();
        let opts = &mut self.tool_options;
        egui::ComboBox::from_label(s.brush_label)
            .selected_text(brush_label(opts.brush.radius))
            .show_ui(ui, |ui| {
                for r in 0..=MAX_RADIUS {
                    ui.selectable_value(&mut opts.brush.radius, r, brush_label(r));
                }
            });
        ui.add_enabled_ui(opts.brush.radius > 0, |ui| {
            ui.selectable_value(&mut opts.brush.shape, BrushShape::Cube, s.cube_label);
            ui.selectable_value(&mut opts.brush.shape, BrushShape::Sphere, s.sphere_label);
        });
        ui.separator();
        ui.label(s.mirror_label).on_hover_text(s.mirror_hint);
        ui.checkbox(&mut opts.symmetry.x, "X");
        ui.checkbox(&mut opts.symmetry.y, "Y");
        ui.checkbox(&mut opts.symmetry.z, "Z");
    }

    pub(crate) fn selection_row(&mut self, ui: &mut egui::Ui) {
        if self.project.world.is_none() {
            return;
        }
        let s = self.locale.strings();
        let Some(mut sel) = self.selection else {
            ui.weak(if self.selecting {
                s.select_opposite_corner
            } else {
                s.select_first_corner
            });
            return;
        };
        let mut edit = None;
        let mut clear = false;
        let mut save_template = false;
        let dim = sel.max() - sel.min() + IVec3::ONE;
        ui.label(ui_kit::num_text(format!("{}×{}×{}", dim.x, dim.y, dim.z)));
        let (active, grid) = (self.active.clone(), self.project.world.as_ref());
        let Some(grid) = grid else {
            return;
        };
        let block = active.as_deref().map(BlockId::intern);
        if ui
            .add_enabled(block.is_some(), egui::Button::new(s.fill_btn))
            .on_hover_text(s.fill_hint)
            .clicked()
        {
            edit = block.map(|b| fill_selection(sel, b, grid));
        }
        if ui.button(s.clear_btn).on_hover_text(s.clear_hint).clicked() {
            edit = Some(fill_selection(sel, BlockId::AIR, grid));
        }
        ui.menu_button("▾", |ui| {
            for (label, corner) in [(s.from_label, &mut sel.a), (s.to_label, &mut sel.b)] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    for (axis, name) in [(0, "x"), (1, "y"), (2, "z")] {
                        let mut v = corner[axis];
                        if ui.add(egui::DragValue::new(&mut v).prefix(name)).changed() {
                            corner[axis] = v;
                        }
                    }
                });
            }
            ui.weak(format!("{} {}", sel.len(), s.cells_unit));
            ui.separator();
            if ui.button(s.hollow).on_hover_text(s.hollow_hint).clicked() {
                edit = Some(hollow_selection(sel, grid));
                ui.close();
            }
            let from = self.selected.as_deref().map(BlockId::intern);
            if ui
                .add_enabled(
                    from.is_some() && block.is_some(),
                    egui::Button::new(s.replace_btn.trim_end_matches('…')),
                )
                .on_hover_text(s.replace_sel_hint)
                .clicked()
            {
                if let (Some(from), Some(to)) = (from, block) {
                    edit = Some(replace_in_selection(sel, from, to, grid));
                }
                ui.close();
            }
            if ui.button(s.shape).on_hover_text(s.shape_hint).clicked() && self.shape.is_none() {
                self.shape = Some(ShapeDialog::new(active.as_deref()));
                ui.close();
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(s.anchor);
                let name = |a: Anchor| match a {
                    Anchor::MinCorner => s.anchor_min,
                    _ => s.anchor_bottom_center,
                };
                egui::ComboBox::from_id_salt("template_anchor")
                    .selected_text(name(self.template_anchor))
                    .show_ui(ui, |ui| {
                        for a in [Anchor::BottomCenter, Anchor::MinCorner] {
                            ui.selectable_value(&mut self.template_anchor, a, name(a));
                        }
                    });
            });
            if ui
                .add_enabled(!self.exporting, egui::Button::new(s.save_template))
                .on_hover_text(s.save_template_hint)
                .clicked()
            {
                save_template = true;
                ui.close();
            }
            if ui.button(s.deselect_btn).clicked() {
                clear = true;
                ui.close();
            }
        });
        self.selection = Some(sel);
        if save_template {
            self.save_template_dialog(sel);
        }
        if clear {
            self.selection = None;
            self.selecting = false;
        }
        if let Some(e) = edit {
            self.apply_edit(e);
        }
    }

    pub(crate) fn viewport(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let ctx = ui.ctx().clone();
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        ui.painter().add(ui_kit::gradient_mesh(
            rect,
            pal.viewport_top,
            pal.viewport_bottom,
        ));
        self.banners(&ctx, rect, &pal);
        if self.project.world.is_none() {
            self.empty_state(ui, rect, &pal);
            return;
        }
        // Floating cards and windows sit on layers above the background one.
        let over_ui = ctx
            .pointer_hover_pos()
            .and_then(|p| ctx.layer_id_at(p))
            .is_some_and(|l| l.order != egui::Order::Background);
        let accepts = viewport_accepts_pointer(over_ui);
        // Sync camera_rig if domain code updated `self.camera` directly (e.g. initial load).
        if self.camera != self.camera_rig.current {
            self.camera_rig.snap(self.camera);
        }

        // Orbit / Pan / Zoom / WASD Fly / Alt+Wheel Brush
        let primary = egui::PointerButton::Primary;
        let (mods, pressed, held, focused) = ctx.input(|i| {
            (
                i.modifiers,
                i.pointer.button_pressed(primary),
                i.pointer.button_down(primary),
                i.focused,
            )
        });
        let orbiting = self.tool == Tool::Orbit && response.dragged_by(primary);
        if orbiting {
            let d = response.drag_delta();
            self.camera_rig.goal.orbit(Vec2::new(d.x, d.y));
        }
        let panning = response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle);
        if panning {
            let d = response.drag_delta();
            if self.camera_rig.nav_mode == NavMode::Fly {
                self.camera_rig.goal.orbit(Vec2::new(d.x, d.y));
            } else {
                self.camera_rig.goal.pan(Vec2::new(d.x, d.y));
            }
        }
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        let fly_active = self.camera_rig.nav_mode == NavMode::Fly
            || response.dragged_by(egui::PointerButton::Secondary);
        if fly_active && !ctx.egui_wants_keyboard_input() {
            let (fwd, rgt, up, boost) = ctx.input(|i| {
                let mut f = 0.0_f32;
                let mut r = 0.0_f32;
                let mut u = 0.0_f32;
                if i.key_down(egui::Key::W) {
                    f += 1.0;
                }
                if i.key_down(egui::Key::S) {
                    f -= 1.0;
                }
                if i.key_down(egui::Key::D) {
                    r += 1.0;
                }
                if i.key_down(egui::Key::A) {
                    r -= 1.0;
                }
                if i.key_down(egui::Key::E) {
                    u += 1.0;
                }
                if i.key_down(egui::Key::Q) {
                    u -= 1.0;
                }
                (f, r, u, i.modifiers.shift)
            });
            if fwd != 0.0 || rgt != 0.0 || up != 0.0 {
                self.camera_rig.fly_step(fwd, rgt, up, dt, boost);
            }
        }
        if accepts && response.hovered() {
            if mods.alt && self.tool.uses_brush() {
                let step: i32 = ctx.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|event| match event {
                            egui::Event::MouseWheel {
                                delta, modifiers, ..
                            } if modifiers.alt => {
                                delta.y.partial_cmp(&0.0).map(|direction| direction as i32)
                            }
                            _ => None,
                        })
                        .sum()
                });
                self.adjust_brush_radius(&ctx, step);
            } else {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    self.camera_rig.goal.zoom(scroll / 50.0);
                }
            }
        }
        if orbiting || panning || (accepts && response.hovered()) {
            ctx.set_cursor_icon(if orbiting || panning {
                egui::CursorIcon::Grabbing
            } else {
                match self.tool {
                    Tool::Orbit => egui::CursorIcon::Grab,
                    Tool::Eyedropper
                    | Tool::FloodFill
                    | Tool::Select
                    | Tool::Path
                    | Tool::Place
                    | Tool::Remove
                    | Tool::Paint
                    | Tool::Paste => egui::CursorIcon::Crosshair,
                }
            });
        }
        if self.camera_rig.step(dt) {
            ctx.request_repaint();
        }
        self.camera = self.camera_rig.current;

        let aspect = (rect.width() / rect.height().max(1.0)).max(0.01);
        let view_proj = self.camera_rig.view_proj(aspect);

        let pointer = ctx
            .pointer_hover_pos()
            .filter(|p| accepts && rect.contains(*p));
        let ray = pointer.map(|pos| {
            let ndc = Vec2::new(
                (pos.x - rect.min.x) / rect.width().max(1.0) * 2.0 - 1.0,
                1.0 - (pos.y - rect.min.y) / rect.height().max(1.0) * 2.0,
            );
            self.camera_rig.ray(ndc, aspect)
        });
        let hover = ray.and_then(|(origin, dir)| {
            let world = self.project.world.as_ref()?;
            pick(world, world.bounds()?, origin, dir)
        });
        let sample =
            hover.and_then(|hit| Some((hit.cell, self.project.world.as_ref()?.get(hit.cell))));
        if let Some(hit) = hover {
            self.last_hover = Some(hit.cell);
        }
        let active = self.active.as_deref().map_or(BlockId::AIR, BlockId::intern);
        let brush_hit = if let Some(stroke) = &self.stroke {
            ray.and_then(|(origin, dir)| {
                if mods.ctrl {
                    let cell = PlaneLock::from_hit(stroke.first).project(origin, dir)?;
                    let far = self.camera.distance * 4.0 + 1000.0;
                    (cell.as_vec3().distance(origin) <= far).then_some(Hit {
                        cell,
                        face: stroke.first.face,
                    })
                } else {
                    pick(&stroke.surface, stroke.surface.bounds()?, origin, dir)
                }
            })
        } else {
            hover
        };
        let guide = brush_hit
            .filter(|_| self.tool.uses_brush() && (!active.is_air() || self.tool == Tool::Remove))
            .map(|hit| self.guide(hit, mods));
        if guide != self.brush_guide {
            self.brush_preview
                .update(guide.map_or_else(Vec::new, BrushGuide::cells));
            self.brush_guide = guide;
        }
        if let Some(kind) = self.tool.brush_kind() {
            if pressed && (response.is_pointer_button_down_on() || response.clicked()) {
                if let (Some(hit), Some(world)) = (brush_hit, &self.project.world) {
                    if guide.is_some_and(|g| g.from.is_some()) {
                        let targets = brush_targets(
                            self.tool,
                            active,
                            world,
                            self.brush_preview.cells.iter().copied(),
                        );
                        let edit = world.plan_set(kind, &targets);
                        self.apply_edit(edit);
                        self.line_anchor = Some((self.tool, self.tool.brush_center(hit)));
                    } else {
                        self.stroke = Some(ActiveStroke {
                            edit: StrokeSession::new(kind),
                            surface: world.clone(),
                            first: hit,
                            previous: None,
                            planar: mods.ctrl,
                        });
                    }
                }
            }
            self.update_stroke(brush_hit.filter(|_| focused && !panning), active, mods.ctrl);
        } else if response.clicked() {
            if let Some(hit) = hover {
                self.use_tool(hit, mods.ctrl);
            }
        }
        if !held || !focused {
            self.finish_stroke();
        }

        let atmosphere = self.current_atmosphere(dt);
        if self.atmosphere_t < 1.0 {
            ctx.request_repaint();
        }
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            SceneCallback {
                view_proj,
                eye: self.camera.eye(),
                highlight: self.highlight,
                show_overlay: self.show_original,
                ao_enabled: self.ao_enabled,
                atmosphere,
                bloom_enabled: self.bloom_enabled,
                water_time: 0.0,
                brush_mesh: std::sync::Arc::clone(&self.brush_preview.vertices),
            },
        ));
        self.brush_preview
            .paint_outline(ui.painter(), rect, view_proj, pal.hover_outline);
        if let Some(hit) = hover.filter(|_| !self.tool.uses_brush()) {
            let (center, symmetry) = (self.project.mirror_center, self.tool_options.symmetry);
            for cell in outline_cells(self.tool, hit, center, symmetry) {
                paint_box_outline(
                    ui.painter(),
                    rect,
                    view_proj,
                    cell,
                    cell,
                    self.pal().hover_outline,
                );
            }
        }
        if let Some(sel) = self.selection {
            paint_box_outline(
                ui.painter(),
                rect,
                view_proj,
                sel.min(),
                sel.max(),
                self.pal().selection,
            );
        }
        if let (Some(sel), Some(d)) = (self.selection, &self.shape) {
            let (lo, hi) = preview_box(sel, &d.kind);
            paint_box_outline(ui.painter(), rect, view_proj, lo, hi, pal.accent);
        }
        if self.tool == Tool::Path {
            for &p in &self.path_points {
                paint_box_outline(ui.painter(), rect, view_proj, p, p, pal.accent);
            }
        }
        if let Some(r) = self
            .check
            .current_report(self.project.revision)
            .filter(|_| self.check.show_marks)
        {
            for issue in &r.issues {
                if let Some(p) = issue.pos {
                    let color = theme::issue_color(issue.kind, &pal);
                    paint_box_outline(ui.painter(), rect, view_proj, p, p, color);
                }
            }
        }
        let now = ctx.input(|i| i.time);
        if let Some(flash) = &self.fill_flash {
            let t = ((now - flash.start) / 0.32) as f32;
            if t < 1.0 {
                for &(cell, distance) in &flash.cells {
                    let opacity = (1.0 - (t * 1.35 - distance).abs() * 7.0).max(0.0) * (1.0 - t);
                    if opacity > 0.0 {
                        if let Some(pos) =
                            screen_pos(rect, view_proj, cell.as_vec3() + Vec3::splat(0.5))
                        {
                            ui.painter().circle_stroke(
                                pos,
                                4.0,
                                (1.5, pal.accent.gamma_multiply(opacity)),
                            );
                        }
                    }
                }
                ctx.request_repaint();
            }
        }
        if let Some(pos) = pointer {
            let caption = if now < self.brush_size_until && self.tool.uses_brush() {
                Some(brush_label(self.tool_options.brush.radius))
            } else {
                guide
                    .and_then(BrushGuide::length)
                    .map(|length| match self.locale {
                        crate::i18n::Locale::En => format!("{length} blocks"),
                        crate::i18n::Locale::Es => format!("{length} bloques"),
                    })
            };
            if let Some(caption) = caption {
                let galley =
                    ui.painter()
                        .layout_no_wrap(caption, egui::FontId::monospace(12.0), pal.text);
                let size = galley.size() + egui::vec2(12.0, 6.0);
                let top_left = (pos + egui::vec2(14.0, 16.0))
                    .min(rect.max - size)
                    .max(rect.min);
                ui.painter()
                    .rect_filled(Rect::from_min_size(top_left, size), 4, pal.card_elevated);
                ui.painter()
                    .galley(top_left + egui::vec2(6.0, 3.0), galley, pal.text);
            }
        }
        self.cursor_hud
            .show(ui, rect, sample, &mut self.thumbs, self.locale, &pal);
        self.tool_rail(&ctx, rect, &pal);
        self.options_pill(&ctx, rect, &pal);
        self.gizmo_widget(&ctx, rect, &pal);
        self.atmosphere_selector(&ctx, rect, &pal);
        if !self.zen.active {
            let s = self.locale.strings();
            if !self.layout.left_open {
                ui_kit::floating(
                    &ctx,
                    "reopen_left",
                    rect.left_center() + egui::vec2(4.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    rect,
                    &pal,
                    |ui| {
                        if ui
                            .small_button(ui_kit::icon(egui_phosphor::regular::CARET_RIGHT))
                            .on_hover_text(s.expand_panel)
                            .clicked()
                        {
                            self.layout.left_open = true;
                        }
                    },
                );
            }
            if !self.layout.right_open {
                ui_kit::floating(
                    &ctx,
                    "reopen_right",
                    rect.right_center() + egui::vec2(-4.0, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    rect,
                    &pal,
                    |ui| {
                        if ui
                            .small_button(ui_kit::icon(egui_phosphor::regular::CARET_LEFT))
                            .on_hover_text(s.expand_panel)
                            .clicked()
                        {
                            self.layout.right_open = true;
                        }
                    },
                );
            }
        }
    }

    /// Compact atmosphere preset + Bloom toggle pill below the 3D gizmo.
    pub(crate) fn atmosphere_selector(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        let pos = rect.right_top() + egui::vec2(-12.0, 128.0);
        ui_kit::floating(
            ctx,
            "atmosphere_pill",
            pos,
            egui::Align2::RIGHT_TOP,
            rect,
            pal,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for preset in AtmospherePreset::ALL {
                        let glyph = match preset {
                            AtmospherePreset::CanteraStudio => egui_phosphor::regular::APERTURE,
                            AtmospherePreset::ClearNoon => egui_phosphor::regular::SUN,
                            AtmospherePreset::GoldenSunset => egui_phosphor::regular::SUN_HORIZON,
                            AtmospherePreset::NightGlow => egui_phosphor::regular::MOON_STARS,
                            AtmospherePreset::ClayMaquette => egui_phosphor::regular::CUBE,
                        };
                        if ui_kit::icon_button(
                            ui,
                            pal,
                            glyph,
                            self.atmosphere == preset,
                            preset.label(),
                        )
                        .clicked()
                        {
                            self.set_atmosphere(preset);
                        }
                    }
                    if ui_kit::icon_button(
                        ui,
                        pal,
                        egui_phosphor::regular::SPARKLE,
                        self.bloom_enabled,
                        "Bloom",
                    )
                    .clicked()
                    {
                        self.bloom_enabled = !self.bloom_enabled;
                    }
                });
            },
        );
    }

    /// Interactive 84x84 cardinal/orthographic 3D gizmo in the top-right corner.
    pub(crate) fn gizmo_widget(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        let pos = rect.right_top() + egui::vec2(-12.0, 12.0);
        ui_kit::floating(
            ctx,
            "gizmo_3d",
            pos,
            egui::Align2::RIGHT_TOP,
            rect,
            pal,
            |ui| {
                let (g_rect, g_resp) =
                    ui.allocate_exact_size(egui::vec2(84.0, 84.0), Sense::click_and_drag());
                if g_resp.dragged() {
                    let d = g_resp.drag_delta();
                    self.camera_rig.goal.orbit(Vec2::new(d.x * 1.5, d.y * 1.5));
                }
                let center = g_rect.center();
                let view = Mat4::look_at_rh(
                    self.camera_rig.current.eye() - self.camera_rig.current.target,
                    Vec3::ZERO,
                    Vec3::Y,
                );
                let axes = [
                    (
                        Vec3::X,
                        "+X",
                        Color32::from_rgb(0xe0, 0x55, 0x55),
                        GizmoAxis::PosX,
                    ),
                    (
                        Vec3::NEG_X,
                        "-X",
                        Color32::from_rgb(0x90, 0x38, 0x38),
                        GizmoAxis::NegX,
                    ),
                    (
                        Vec3::Y,
                        "+Y",
                        Color32::from_rgb(0x55, 0xc8, 0x65),
                        GizmoAxis::PosY,
                    ),
                    (
                        Vec3::NEG_Y,
                        "-Y",
                        Color32::from_rgb(0x38, 0x80, 0x42),
                        GizmoAxis::NegY,
                    ),
                    (
                        Vec3::Z,
                        "+Z",
                        Color32::from_rgb(0x55, 0x90, 0xe8),
                        GizmoAxis::PosZ,
                    ),
                    (
                        Vec3::NEG_Z,
                        "-Z",
                        Color32::from_rgb(0x38, 0x5c, 0x96),
                        GizmoAxis::NegZ,
                    ),
                ];
                let mut projected: Vec<(f32, egui::Pos2, &str, Color32, GizmoAxis)> = axes
                    .iter()
                    .map(|(dir, lbl, col, ax)| {
                        let v = view.transform_vector3(*dir);
                        let screen = egui::pos2(center.x + v.x * 28.0, center.y - v.y * 28.0);
                        (v.z, screen, *lbl, *col, *ax)
                    })
                    .collect();
                projected.sort_by(|a, b| a.0.total_cmp(&b.0));

                let p = ui.painter();
                for (_, end, lbl, col, _) in &projected {
                    p.line_segment([center, *end], (1.5, *col));
                    p.circle_filled(*end, 8.0, *col);
                    p.text(
                        *end,
                        egui::Align2::CENTER_CENTER,
                        *lbl,
                        egui::FontId::monospace(8.0),
                        Color32::WHITE,
                    );
                }
                if g_resp.clicked() {
                    if let Some(click_pos) = g_resp.interact_pointer_pos() {
                        if let Some((_, _, _, _, ax)) = projected
                            .iter()
                            .rev()
                            .find(|(_, end, _, _, _)| end.distance(click_pos) <= 10.0)
                        {
                            self.camera_rig.snap_to_axis(*ax);
                        }
                    }
                }
                ui.horizontal(|ui| {
                    let s = self.locale.strings();
                    let ortho_lbl = match self.camera_rig.projection {
                        ProjectionMode::Perspective => s.gizmo_persp,
                        ProjectionMode::Orthographic => s.gizmo_ortho,
                    };
                    if ui.small_button(ortho_lbl).clicked() {
                        self.camera_rig.toggle_projection();
                    }
                    if ui.small_button(s.gizmo_iso).clicked() {
                        self.camera_rig.snap_to_axis(GizmoAxis::Iso);
                    }
                });
            },
        );
    }

    pub(crate) fn frame_overlay(&mut self, ctx: &egui::Context) {
        let Some(stats) = &mut self.fps else { return };
        stats.push(ctx.input(|i| i.unstable_dt));
        // Continuous repaint so the mean reflects rendering cost, not idle time.
        ctx.request_repaint();
        if let Some(ms) = stats.mean_ms() {
            // Also to stderr, so a measurement run can be logged to a file.
            if ctx.cumulative_frame_nr().is_multiple_of(120) {
                stats.log_mean(ms);
            }
            let pos = ctx.content_rect().right_top() + egui::vec2(-8.0, 32.0);
            ctx.debug_painter().text(
                pos,
                egui::Align2::RIGHT_TOP,
                format!("{ms:.2} ms"),
                egui::FontId::monospace(12.0),
                Color32::WHITE,
            );
        }
    }
}

/// Phosphor glyph for a tool in the floating rail.
/// Where the options pill may sit: the viewport right of the tool rail,
/// minus a margin on each side.
pub(crate) fn pill_span(rect: Rect) -> Rect {
    let min = egui::pos2(rect.left() + 68.0, rect.top() + 12.0);
    let max = egui::pos2(rect.right() - 12.0, rect.bottom() - 12.0);
    Rect::from_min_max(min, max.max(min))
}

pub(crate) fn tool_icon(tool: Tool) -> &'static str {
    use egui_phosphor::regular as icon;
    match tool {
        Tool::Orbit => icon::ARROWS_CLOCKWISE,
        Tool::Place => icon::CUBE,
        Tool::Remove => icon::ERASER,
        Tool::Paint => icon::PAINT_BRUSH,
        Tool::Eyedropper => icon::EYEDROPPER,
        Tool::Select => icon::SELECTION,
        Tool::Path => icon::PATH,
        Tool::Paste => icon::STAMP,
        Tool::FloodFill => icon::PAINT_BUCKET,
    }
}

pub(crate) fn brush_label(radius: u32) -> String {
    let n = radius * 2 + 1;
    format!("{n}×{n}×{n}")
}

/// Draws the 12 edges of the box of cells from `lo` to `hi` (both
/// included) over the viewport.
pub(crate) fn paint_box_outline(
    painter: &egui::Painter,
    rect: Rect,
    view_proj: Mat4,
    lo: IVec3,
    hi: IVec3,
    color: Color32,
) {
    let to_screen = |p: Vec3| {
        let clip = view_proj * p.extend(1.0);
        (clip.w > 0.0).then(|| {
            let ndc = clip.truncate() / clip.w;
            egui::pos2(
                rect.min.x + (ndc.x + 1.0) / 2.0 * rect.width(),
                rect.min.y + (1.0 - ndc.y) / 2.0 * rect.height(),
            )
        })
    };
    let (base, span) = (lo.as_vec3(), (hi - lo + IVec3::ONE).as_vec3());
    let corner = |i: u32| {
        base + span * Vec3::new((i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32)
    };
    let stroke = egui::Stroke::new(2.0, color);
    for a in 0..8u32 {
        for bit in [1u32, 2, 4] {
            let b = a | bit;
            if b == a {
                continue;
            }
            if let (Some(p), Some(q)) = (to_screen(corner(a)), to_screen(corner(b))) {
                painter.line_segment([p, q], stroke);
            }
        }
    }
}

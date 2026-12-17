use crate::app::*;
use crate::panels::paste::PastePreview;
use crate::panels::pattern::PatternEditor;
use crate::panels::road::{self, RoadParams};
use crate::panels::shapes::{preview_box, shape_preview, ShapeDialog, ShapeKind};
use crate::theme::{self, Palette};
use crate::tools::{
    brush_targets, cycle_block_orientation, edit_control_node, fill_selection, hollow_selection,
    node_midpoint, outline_cells, replace_in_selection, transform_selection,
    viewport_accepts_pointer, Anchor, BrushShape, NodeEdit, PlaneLock, Selection, StrokeSession,
    Tool, MAX_RADIUS,
};
use crate::ui_kit;
use crate::view::camera::{GizmoAxis, NavMode, ProjectionMode};
use crate::view::pick::{
    axis_position, box_handles, neighbor, pick, pick_box_handle, pick_control_node, pick_where,
    resize_box_handle, Hit, Ray,
};
use crate::view::render::{
    dimension_rulers, ghost_blocks, ghost_vertices, screen_pos, AtmospherePreset, CadBox, CadGizmo,
    Comparison, OverlayVertex, SceneCallback, NO_HIGHLIGHT,
};
use cantera_world::{BlockId, IBox, Orient};
use eframe::egui::{self, Color32, Rect, Sense};
use eframe::egui_wgpu;
use glam::{IVec3, Mat4, Vec2, Vec3};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct ViewportEdit {
    drag: Option<GizmoDrag>,
    pending_click: Option<PendingClick>,
    ghost_key: GhostKey,
    ghost: Arc<[OverlayVertex]>,
    structure_ghost: Arc<[OverlayVertex]>,
    road_ghost: Arc<[OverlayVertex]>,
    road_preview_gen: Option<u64>,
    routed_road: Option<Arc<[OverlayVertex]>>,
    pub entity_popover: bool,
    pub entity_anchor: Option<egui::Pos2>,
}

impl ViewportEdit {
    pub(crate) fn complete_road_preview(&mut self, gen: u64, mesh: Arc<[OverlayVertex]>) {
        if self.road_preview_gen == Some(gen) {
            self.routed_road = Some(mesh);
        }
    }

    fn combine_ghosts(&mut self) {
        self.ghost = match (self.structure_ghost.is_empty(), self.road_ghost.is_empty()) {
            (true, _) => Arc::clone(&self.road_ghost),
            (_, true) => Arc::clone(&self.structure_ghost),
            _ => [&*self.structure_ghost, &*self.road_ghost].concat().into(),
        };
    }
}

struct PendingClick {
    hit: Hit,
    tool: Tool,
    ctrl: bool,
    deadline: f64,
    revision: u64,
}

#[derive(Default, PartialEq)]
struct GhostKey {
    paste: Option<PastePreview>,
    shape: Option<(Selection, ShapeKind, PatternEditor)>,
    road: Option<(Vec<IVec3>, RoadParams)>,
    revision: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Curve {
    Road,
    Sweep,
}

enum GizmoDrag {
    Node {
        curve: Curve,
        index: usize,
        start: IVec3,
        along: Option<f32>,
        vertical: bool,
    },
    Box {
        bounds: IBox,
        handle: usize,
        point: Vec3,
        along: f32,
    },
    Move {
        selection: Selection,
        axis: usize,
        point: Vec3,
        along: f32,
        offset: IVec3,
        clone: bool,
        revision: u64,
    },
}

struct Gizmos {
    radius: f32,
    curve: Option<Curve>,
    nodes: Vec<Vec3>,
    midpoints: Vec<Vec3>,
    bounds: Option<IBox>,
    axes: Option<[Vec3; 4]>,
}

const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

impl Gizmos {
    fn geometry(&self, pal: &Palette) -> Vec<CadGizmo> {
        let mut marks = Vec::new();
        for (i, &center) in self.nodes.iter().enumerate() {
            marks.push(CadGizmo {
                from: i.checked_sub(1).map(|j| self.nodes[j]),
                center,
                radius: self.radius,
                color: pal.accent,
            });
        }
        if let Some(bounds) = self.bounds {
            marks.extend(box_handles(bounds).map(|center| CadGizmo {
                from: None,
                center,
                radius: self.radius,
                color: pal.selection,
            }));
        }
        if let Some(axes) = self.axes {
            for (&center, color) in axes[1..].iter().zip(axis_colors()) {
                marks.push(CadGizmo {
                    from: Some(axes[0]),
                    center,
                    radius: self.radius,
                    color,
                });
            }
        }
        marks
    }

    fn labels(&self, painter: &egui::Painter, rect: Rect, view: Mat4, pal: &Palette) {
        let painter = painter.with_clip_rect(rect);
        let paint = |point, text: &str, color| {
            if let Some(pos) = screen_pos(rect, view, point).filter(|p| rect.contains(*p)) {
                painter.circle_filled(pos, 8.0, pal.card_elevated);
                painter.text(
                    pos,
                    egui::Align2::CENTER_CENTER,
                    text,
                    egui::FontId::monospace(11.0),
                    color,
                );
            }
        };
        for (i, &point) in self.nodes.iter().enumerate() {
            paint(point, &(i + 1).to_string(), pal.text);
        }
        for &point in &self.midpoints {
            paint(point, crate::i18n::INSERT_NODE_MARK, pal.accent);
        }
        if let Some(axes) = self.axes {
            for ((&point, text), color) in axes[1..]
                .iter()
                .zip(crate::i18n::AXIS_MARKS)
                .zip(axis_colors())
            {
                paint(point, text, color);
            }
        }
    }
}

fn axis_colors() -> [Color32; 3] {
    [
        Color32::from_rgb(245, 110, 108),
        Color32::from_rgb(115, 214, 140),
        Color32::from_rgb(103, 162, 248),
    ]
}

fn selection_size(sel: Selection, s: &crate::i18n::Strings) -> String {
    let dim = sel.max().as_i64vec3() - sel.min().as_i64vec3() + 1;
    format!(
        "{} × {} × {} ({} {})",
        dim.x,
        dim.y,
        dim.z,
        sel.len(),
        s.cells_unit
    )
}

/// Interactive Y range, expressed as inclusive block layer indices.
#[derive(Default)]
pub(crate) struct Cutaway {
    enabled: bool,
    guide: bool,
    range: Option<[i32; 2]>,
    dragging: Option<usize>,
    counts: Option<LayerCounts>,
}

struct LayerCounts {
    revision: u64,
    y: i32,
    blocks: std::collections::BTreeMap<BlockId, u64>,
}

impl Cutaway {
    pub fn active(&self) -> bool {
        self.enabled || self.guide
    }

    fn layers(&self) -> Option<[i32; 2]> {
        self.active().then_some(self.range).flatten()
    }
}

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
        let mut orient = None;
        ui.label(ui_kit::num_text(selection_size(sel, s)));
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
            ui.checkbox(&mut self.transform_selection, s.selection_transform)
                .on_hover_text(s.selection_transform_hint);
            if self.transform_selection {
                if ui.button(s.selection_rotate).clicked() {
                    orient = Orient::turned(90);
                    ui.close();
                }
                if ui.button(s.selection_mirror).clicked() {
                    orient = Some(Orient {
                        mirror_x: true,
                        ..Orient::IDENTITY
                    });
                    ui.close();
                }
            }
            ui.separator();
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
            self.transform_selection = false;
        }
        if let Some(e) = edit {
            self.apply_edit(e);
        }
        if let Some(orient) = orient {
            self.apply_selection_transform(sel, IVec3::ZERO, orient, false);
        }
    }

    fn apply_selection_transform(
        &mut self,
        sel: Selection,
        offset: IVec3,
        orient: Orient,
        clone: bool,
    ) {
        if let Some((edit, after)) = self
            .project
            .world
            .as_ref()
            .and_then(|world| transform_selection(sel, world, offset, orient, clone))
        {
            self.apply_edit(edit);
            self.selection = Some(after);
        }
    }

    fn curve_nodes(&self, curve: Curve) -> Option<&[IVec3]> {
        match curve {
            Curve::Road if self.tool == Tool::Path => Some(&self.path_points),
            Curve::Sweep => match &self.shape.as_ref()?.kind {
                ShapeKind::Sweep { points, .. } => Some(points),
                _ => None,
            },
            _ => None,
        }
    }

    fn edit_curve(&mut self, curve: Curve, edit: NodeEdit) {
        match curve {
            Curve::Road if self.tool == Tool::Path => {
                let grounded_midpoint = if let NodeEdit::Insert(i) = edit {
                    self.path_points
                        .get(i..)
                        .and_then(|points| {
                            let [a, b, ..] = points else { return None };
                            (*a == self.road_node(*a) && *b == self.road_node(*b))
                                .then(|| self.road_node(node_midpoint(*a, *b).round().as_ivec3()))
                        })
                        .map(|point| (i + 1, point))
                } else {
                    None
                };
                edit_control_node(&mut self.path_points, edit);
                if let Some((i, point)) = grounded_midpoint {
                    edit_control_node(&mut self.path_points, NodeEdit::Move(i, point));
                }
                self.road_error = None;
            }
            Curve::Sweep => {
                if let Some(dialog) = &mut self.shape {
                    if let ShapeKind::Sweep { points, .. } = &mut dialog.kind {
                        edit_control_node(points, edit);
                        dialog.error = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn gizmos(&self, viewport_height: f32) -> Gizmos {
        let curve = [Curve::Sweep, Curve::Road].into_iter().find(|&curve| {
            self.curve_nodes(curve)
                .is_some_and(|nodes| !nodes.is_empty())
        });
        let nodes = curve.and_then(|c| self.curve_nodes(c)).unwrap_or_default();
        let lift = Vec3::new(0.5, 1.15, 0.5);
        let radius = (self.camera.distance * 7.0 / viewport_height.max(1.0)).clamp(0.18, 8.0);
        let bounds = self
            .selection
            .filter(|_| !self.selecting && (self.tool == Tool::Select || self.transform_selection))
            .and_then(|sel| sel.to_box());
        let axes = bounds.filter(|_| self.transform_selection).map(|b| {
            let start = b.max.as_vec3() + Vec3::ONE + Vec3::splat(radius * 2.0);
            [
                start,
                start + Vec3::X * radius * 6.0,
                start + Vec3::Y * radius * 6.0,
                start + Vec3::Z * radius * 6.0,
            ]
        });
        Gizmos {
            radius,
            curve,
            nodes: nodes.iter().map(|n| n.as_vec3() + lift).collect(),
            midpoints: nodes
                .windows(2)
                .map(|n| node_midpoint(n[0], n[1]) + lift)
                .collect(),
            bounds,
            axes,
        }
    }

    /// Claims pointer gestures for gizmos before the active world tool runs.
    fn interact_gizmos(
        &mut self,
        response: &egui::Response,
        ray: Option<Ray>,
        hover: Option<Hit>,
        gizmos: &Gizmos,
    ) -> bool {
        let (mods, pressed, held, released, focused, moved) = response.ctx.input(|i| {
            let button = egui::PointerButton::Primary;
            (
                i.modifiers,
                i.pointer.button_pressed(button),
                i.pointer.button_down(button),
                i.pointer.button_released(button),
                i.focused,
                i.pointer.delta() != egui::Vec2::ZERO,
            )
        });
        if let Some(mut drag) = self.viewport_edit.drag.take() {
            if focused {
                if let Some(ray) = ray.filter(|_| moved) {
                    self.update_gizmo_drag(&mut drag, ray, hover, mods.alt);
                }
                if held {
                    self.viewport_edit.drag = Some(drag);
                } else if released {
                    if let GizmoDrag::Move {
                        selection,
                        offset,
                        clone,
                        revision,
                        ..
                    } = drag
                    {
                        if self.project.revision == revision {
                            self.apply_selection_transform(
                                selection,
                                offset,
                                Orient::IDENTITY,
                                clone,
                            );
                        }
                    }
                }
            }
            return true;
        }
        let Some(ray) = ray else { return false };
        if let Some(curve) = gizmos.curve {
            if let Some(index) = pick_control_node(ray, &gizmos.nodes, gizmos.radius) {
                if response.secondary_clicked() {
                    self.edit_curve(curve, NodeEdit::Delete(index));
                }
                if pressed && response.is_pointer_button_down_on() {
                    if let Some(start) = self
                        .curve_nodes(curve)
                        .and_then(|nodes| nodes.get(index))
                        .copied()
                    {
                        self.viewport_edit.drag = Some(GizmoDrag::Node {
                            curve,
                            index,
                            start,
                            vertical: mods.alt,
                            along: axis_position(ray, start.as_vec3() + Vec3::splat(0.5), Vec3::Y),
                        });
                    }
                }
                response.ctx.set_cursor_icon(egui::CursorIcon::Grab);
                return true;
            }
            if let Some(index) = pick_control_node(ray, &gizmos.midpoints, gizmos.radius * 0.7) {
                if response.clicked() {
                    self.edit_curve(curve, NodeEdit::Insert(index));
                }
                response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                return true;
            }
        }
        if let (Some(selection), Some(axes)) = (self.selection, gizmos.axes) {
            if let Some(axis) = pick_control_node(ray, &axes[1..], gizmos.radius) {
                if pressed && response.is_pointer_button_down_on() {
                    if let Some(along) = axis_position(ray, axes[0], AXES[axis]) {
                        self.viewport_edit.drag = Some(GizmoDrag::Move {
                            selection,
                            axis,
                            point: axes[0],
                            along,
                            offset: IVec3::ZERO,
                            clone: mods.alt,
                            revision: self.project.revision,
                        });
                    }
                }
                response.ctx.set_cursor_icon(egui::CursorIcon::Grab);
                return true;
            }
        }
        if let Some(bounds) = gizmos.bounds {
            if let Some(handle) = pick_box_handle(ray, bounds, gizmos.radius) {
                if pressed && response.is_pointer_button_down_on() {
                    let point = box_handles(bounds)[handle];
                    if let Some(along) = axis_position(ray, point, AXES[handle / 2]) {
                        self.viewport_edit.drag = Some(GizmoDrag::Box {
                            bounds,
                            handle,
                            point,
                            along,
                        });
                    }
                }
                response.ctx.set_cursor_icon(egui::CursorIcon::Grab);
                return true;
            }
        }
        false
    }

    fn update_gizmo_drag(&mut self, drag: &mut GizmoDrag, ray: Ray, hover: Option<Hit>, alt: bool) {
        match drag {
            GizmoDrag::Node {
                curve,
                index,
                start,
                along,
                vertical,
            } => {
                let Some(current) = self
                    .curve_nodes(*curve)
                    .and_then(|nodes| nodes.get(*index))
                    .copied()
                else {
                    return;
                };
                if *vertical != alt {
                    *start = current;
                    *along = axis_position(ray, start.as_vec3() + Vec3::splat(0.5), Vec3::Y);
                    *vertical = alt;
                }
                let target = if alt {
                    along.and_then(|initial| {
                        let at = axis_position(ray, start.as_vec3() + Vec3::splat(0.5), Vec3::Y)?;
                        Some(start.saturating_add(IVec3::Y * (at - initial).round() as i32))
                    })
                } else {
                    hover.map(|hit| {
                        if *curve == Curve::Road {
                            self.road_node(hit.cell)
                        } else {
                            hit.cell
                        }
                    })
                };
                if let Some(mut target) = target {
                    target.y = target.y.clamp(crate::tools::Y_MIN, crate::tools::Y_MAX);
                    if current != target {
                        self.edit_curve(*curve, NodeEdit::Move(*index, target));
                    }
                }
            }
            GizmoDrag::Box {
                bounds,
                handle,
                point,
                along,
            } => {
                let axis = *handle / 2;
                if let Some(at) = axis_position(ray, *point, AXES[axis]) {
                    let face = if handle.is_multiple_of(2) {
                        bounds.max
                    } else {
                        bounds.min
                    };
                    let mut cell = face[axis].saturating_add((at - *along).round() as i32);
                    if axis == 1 {
                        cell = cell.clamp(crate::tools::Y_MIN, crate::tools::Y_MAX);
                    }
                    let resized = resize_box_handle(*bounds, *handle, cell);
                    self.selection = Some(Selection {
                        a: resized.min,
                        b: resized.max,
                    });
                }
            }
            GizmoDrag::Move {
                axis,
                point,
                along,
                offset,
                ..
            } => {
                if let Some(at) = axis_position(ray, *point, AXES[*axis]) {
                    offset[*axis] = (at - *along).round() as i32;
                }
            }
        }
    }

    fn update_preview_ghost(&mut self, hover: Option<Hit>) {
        let Some(world) = self.project.world.as_ref() else {
            return;
        };
        let paste = hover
            .filter(|_| self.tool == Tool::Paste)
            .and_then(|hit| PastePreview::new(neighbor(hit.cell, hit.face), &self.paste));
        let shape = self
            .selection
            .zip(self.shape.as_ref())
            .map(|(sel, d)| (sel, d.kind.clone(), d.pattern.clone()));
        let road = (self.tool == Tool::Path)
            .then(|| {
                let mut points = self.path_points.clone();
                if !points.is_empty() && self.viewport_edit.drag.is_none() {
                    if let Some(hit) = hover {
                        let cursor = self.road_node(hit.cell);
                        if points.last() != Some(&cursor) {
                            points.push(cursor);
                        }
                    }
                }
                (points, self.road.clone())
            })
            .filter(|(points, _)| points.len() >= 2);
        let key = GhostKey {
            paste,
            shape,
            road,
            revision: self.project.revision,
        };
        let state = &mut self.viewport_edit;
        let revision_changed = key.revision != state.ghost_key.revision;
        let structure_changed = key.paste != state.ghost_key.paste
            || key.shape != state.ghost_key.shape
            || (key.paste.is_some() && revision_changed);
        let road_changed =
            key.road != state.ghost_key.road || (key.road.is_some() && revision_changed);
        if structure_changed {
            let mut blocks = Vec::new();
            if let Some(paste) = &key.paste {
                blocks.extend(paste.blocks(world));
            }
            if let (Some((sel, _, _)), Some(dialog)) = (&key.shape, &self.shape) {
                if let Ok(preview) = shape_preview(*sel, dialog) {
                    blocks.extend(ghost_blocks(&preview));
                }
            }
            state.structure_ghost = ghost_vertices(blocks);
        }
        let routed = state.routed_road.take();
        if road_changed {
            state.road_preview_gen = None;
            state.road_ghost = Arc::default();
            if let Some((points, params)) = &key.road {
                if let Ok(block) = BlockId::parse(params.block.trim()) {
                    state.road_ghost =
                        ghost_vertices(road::ribbon(world, points, params.width, block));
                    if params.max_slope.is_some() {
                        state.road_preview_gen =
                            Some(self.worker.submit(crate::jobs::Job::RoadPreview {
                                world: world.clone(),
                                points: points.clone(),
                                params: params.clone(),
                            }));
                    }
                }
            }
        } else if let Some(mesh) = &routed {
            state.road_ghost = Arc::clone(mesh);
        }
        if structure_changed || road_changed || routed.is_some() {
            state.combine_ghosts();
        }
        state.ghost_key = key;
    }

    fn contextual_click(
        &mut self,
        response: &egui::Response,
        hit: Hit,
        kind: crate::panels::entity::EntityKind,
        mods: egui::Modifiers,
    ) {
        let ctx = &response.ctx;
        let now = ctx.input(|i| i.time);
        let prior = self.viewport_edit.pending_click.take();
        if mods.alt
            || (response.double_clicked() && prior.as_ref().is_some_and(|p| p.hit.cell == hit.cell))
        {
            if let Some(world) = &self.project.world {
                use crate::panels::entity::{error_text, EntityDialog};
                let version = self.project.mc.map_or(i32::MAX, |mc| mc.data_version);
                match EntityDialog::from_world(kind, hit.cell, world, version) {
                    Ok(dialog) => {
                        self.entity_dialog = Some(dialog);
                        self.viewport_edit.entity_popover = true;
                    }
                    Err(error) => {
                        self.project.error = Some(error_text(&error, self.locale.strings()))
                    }
                }
            }
            return;
        }
        if let Some(click) = prior {
            self.finish_pending_click(click);
        }
        let delay = ctx.options(|o| o.input_options.max_double_click_delay);
        self.viewport_edit.pending_click = Some(PendingClick {
            hit,
            tool: self.tool,
            ctrl: mods.ctrl,
            deadline: now + delay,
            revision: self.project.revision,
        });
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay));
    }

    fn finish_pending_click(&mut self, click: PendingClick) {
        if self.tool == click.tool && self.project.revision == click.revision {
            self.use_tool(click.hit, click.ctrl);
        }
    }

    fn viewport_orientation(
        &mut self,
        ctx: &egui::Context,
        hover: Option<Hit>,
        mods: egui::Modifiers,
    ) {
        if ctx.egui_wants_keyboard_input()
            || mods.command
            || mods.ctrl
            || self.stroke.is_some()
            || self.viewport_edit.drag.is_some()
        {
            return;
        }
        let (r, m) = ctx.input(|i| (i.key_pressed(egui::Key::R), i.key_pressed(egui::Key::M)));
        if let Some(sel) = self
            .selection
            .filter(|_| self.transform_selection && !self.selecting)
        {
            if mods.alt && r {
                self.apply_selection_transform(
                    sel,
                    IVec3::ZERO,
                    Orient::turned(90).unwrap(),
                    false,
                );
                return;
            }
            if m && !mods.alt {
                self.apply_selection_transform(
                    sel,
                    IVec3::ZERO,
                    Orient {
                        mirror_x: true,
                        ..Orient::IDENTITY
                    },
                    false,
                );
                return;
            }
        }
        if !r || mods.alt {
            return;
        }
        if self.tool == Tool::Paste {
            self.paste.rotate_stamp();
        } else if let (Some(hit), Some(world)) = (hover, &self.project.world) {
            if let Some(block) = cycle_block_orientation(world.get(hit.cell), mods.shift) {
                let edit = if let Some(nbt) = world.entity(hit.cell) {
                    world.plan_entity(hit.cell, block, Some(nbt.clone()))
                } else {
                    world.plan_set(cantera_world::EditKind::Paint, &[(hit.cell, block)])
                };
                self.apply_edit(edit);
            }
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
        let (terrain_preview, preview_cut) = if let Some(dialog) =
            self.terrain.as_ref().filter(|dialog| {
                dialog.tab == crate::panels::terrain::TerrainTab::Generate && dialog.map.live
            }) {
            (dialog.map.preview(), dialog.map.preview_cut())
        } else if self.weather.open {
            (self.weather_map.preview(), None)
        } else {
            (Default::default(), None)
        };
        if self.project.world.is_none() && terrain_preview.is_empty() {
            self.terrain_preview_visible = false;
            self.empty_state(ui, rect, &pal);
            return;
        }
        // Floating cards and windows sit on layers above the background one.
        let over_ui = ctx
            .pointer_hover_pos()
            .and_then(|p| ctx.layer_id_at(p))
            .is_some_and(|l| l.order != egui::Order::Background);
        let catalog_arc = cantera_core::catalog::active();
        let recent_ids: Vec<BlockId> = self
            .recent_blocks
            .iter()
            .take(4)
            .map(|id| BlockId::intern(id))
            .collect();
        if let Some(choice) = self
            .pie_menu
            .show(&ctx, self.locale, &pal, &catalog_arc, &recent_ids)
        {
            match choice {
                crate::ui::pie_menu::PieChoice::Tool(t) => self.tool = t,
                crate::ui::pie_menu::PieChoice::Block(b) => {
                    self.active = Some(b.name().to_string());
                }
                crate::ui::pie_menu::PieChoice::Frame => self.frame(),
                crate::ui::pie_menu::PieChoice::FillSelection => {
                    if let (Some(sel), Some(world), Some(active)) =
                        (self.selection, &self.project.world, &self.active)
                    {
                        let edit = fill_selection(sel, BlockId::intern(active), world);
                        self.apply_edit(edit);
                    }
                }
            }
        }
        let accepts = viewport_accepts_pointer(over_ui) && !self.pie_menu.is_open();
        // Sync camera_rig if domain code updated `self.camera` directly (e.g. initial load).
        if self.camera != self.camera_rig.current {
            self.camera_rig.snap(self.camera);
        }
        if !self.terrain_preview_visible && !terrain_preview.is_empty() {
            let (min, max) = terrain_preview.iter().fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(min, max), tile| (min.min(tile.min), max.max(tile.max)),
            );
            let mut camera = crate::view::camera::OrbitCamera::framing((max - min).as_uvec3());
            camera.target = (min + max) * 0.5;
            self.camera_rig.set_goal(camera);
        }
        let preview_enabled = self.terrain.as_ref().is_some_and(|dialog| {
            dialog.tab == crate::panels::terrain::TerrainTab::Generate && dialog.map.live
        }) || (self.weather.open && self.weather_map.live);
        self.terrain_preview_visible =
            preview_enabled && (self.terrain_preview_visible || !terrain_preview.is_empty());
        let bounds = self.viewport_bounds();
        if let Some(bounds) = bounds {
            self.cutaway_controls(&ctx, rect, &pal, bounds);
        }
        let layers = self.cutaway.layers();
        let solo = self.active_xray();
        if layers.is_some() || solo.is_some() {
            self.update_lod();
        }
        let pick_cell = |world: &cantera_world::EditedWorld, origin, dir| {
            let mut bounds = bounds?;
            if layers.is_none() && solo.is_none() {
                return pick(world, bounds, origin, dir);
            }
            if let Some([min, max]) = layers {
                bounds.min.y = min;
                bounds.max.y = max;
            }
            pick_where(bounds, origin, dir, |cell| {
                let block = world.get(cell);
                !block.is_air()
                    && layers.is_none_or(|[min, max]| (min..=max).contains(&cell.y))
                    && solo.is_none_or(|id| block.index() == id)
            })
        };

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
        let orbiting = self.tool == Tool::Orbit
            && response.dragged_by(primary)
            && self.viewport_edit.drag.is_none();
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
            pick_cell(world, origin, dir)
        });
        let sample =
            hover.and_then(|hit| Some((hit.cell, self.project.world.as_ref()?.get(hit.cell))));
        if let Some(hit) = hover {
            self.last_hover = Some(hit.cell);
        }
        let gizmos = self.gizmos(rect.height());
        let grabbed = self.interact_gizmos(&response, ray, hover, &gizmos);
        let now = ctx.input(|i| i.time);
        let entity = hover.and_then(|hit| {
            let world = self.project.world.as_ref()?;
            Some((
                hit,
                crate::ui::entity_editors::contextual_kind(world.get(hit.cell))?,
            ))
        });
        let contextual = !grabbed && self.stroke.is_none() && entity.is_some();
        if contextual && response.clicked() {
            if let Some((hit, kind)) = entity {
                self.contextual_click(&response, hit, kind, mods);
            }
        } else if self
            .viewport_edit
            .pending_click
            .as_ref()
            .is_some_and(|p| p.deadline <= now || response.clicked())
        {
            if let Some(click) = self.viewport_edit.pending_click.take() {
                self.finish_pending_click(click);
            }
        }
        if pointer.is_some() && focused {
            self.viewport_orientation(&ctx, hover, mods);
        }
        if self.selecting && self.tool == Tool::Select && !grabbed {
            if let (Some(sel), Some(hit)) = (&mut self.selection, hover) {
                sel.b = hit.cell;
            }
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
                    pick_cell(&stroke.surface, origin, dir)
                }
            })
        } else {
            hover
        };
        let guide = brush_hit
            .filter(|_| {
                !grabbed
                    && self.tool.uses_brush()
                    && (!active.is_air() || self.tool == Tool::Remove)
            })
            .map(|hit| self.guide(hit, mods));
        if guide != self.brush_guide {
            self.brush_preview
                .update(guide.map_or_else(Vec::new, BrushGuide::cells));
            self.brush_guide = guide;
        }
        if let Some(kind) = self.tool.brush_kind() {
            let ordinary_press = pressed
                && !contextual
                && (response.is_pointer_button_down_on() || response.clicked());
            let entity_drag = contextual && !mods.alt && response.drag_started_by(primary);
            if !grabbed && (ordinary_press || entity_drag) {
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
        } else if !grabbed && !contextual && response.clicked() {
            if let Some(hit) = hover {
                self.use_tool(hit, mods.ctrl);
            }
        }
        if !held || !focused {
            self.finish_stroke();
        }
        self.update_preview_ghost(hover.filter(|_| !grabbed));
        if !self.viewport_edit.ghost.is_empty() {
            ctx.request_repaint();
        }
        self.viewport_edit.entity_anchor = self
            .entity_dialog
            .as_ref()
            .and_then(|dialog| screen_pos(rect, view_proj, dialog.pos.as_vec3() + Vec3::splat(0.5)))
            .filter(|pos| rect.contains(*pos));
        let gizmos = self.gizmos(rect.height());

        let atmosphere = self.current_atmosphere(dt);
        if self.atmosphere_t < 1.0 {
            ctx.request_repaint();
        }
        let comparison = if layers.is_some() || solo.is_some() || !terrain_preview.is_empty() {
            Comparison::Off
        } else {
            self.comparison(ui, rect, &pal)
        };
        let split = match comparison {
            Comparison::Split(split_x) => Some(egui::lerp(rect.x_range(), split_x)),
            Comparison::Off | Comparison::Opacity(_) => None,
        };
        let mut boxes = Vec::new();
        if let Some(hit) = hover.filter(|_| !self.tool.uses_brush()) {
            let (center, symmetry) = (self.project.mirror_center, self.tool_options.symmetry);
            for cell in outline_cells(self.tool, hit, center, symmetry) {
                boxes.push(CadBox {
                    bounds: IBox::new(cell, cell),
                    color: pal.hover_outline,
                    selection: false,
                });
            }
        }
        if let Some(sel) = self.selection {
            boxes.push(CadBox {
                bounds: IBox::new(sel.min(), sel.max()),
                color: pal.selection,
                selection: true,
            });
        }
        if let (Some(sel), Some(d)) = (self.selection, &self.shape) {
            let (lo, hi) = preview_box(sel, &d.kind);
            boxes.push(CadBox {
                bounds: IBox::new(lo, hi),
                color: pal.accent,
                selection: false,
            });
        }
        if let Some(GizmoDrag::Move {
            selection, offset, ..
        }) = &self.viewport_edit.drag
        {
            if *offset != IVec3::ZERO {
                boxes.push(CadBox {
                    bounds: IBox::new(
                        selection.min().saturating_add(*offset),
                        selection.max().saturating_add(*offset),
                    ),
                    color: pal.accent,
                    selection: true,
                });
            }
        }
        if let Some(r) = self
            .check
            .current_report(self.project.revision)
            .filter(|_| self.check.show_marks)
        {
            for issue in &r.issues {
                if let Some(p) = issue.pos {
                    boxes.push(CadBox {
                        bounds: IBox::new(p, p),
                        color: theme::issue_color(issue.kind, &pal),
                        selection: false,
                    });
                }
            }
        }
        let rulers = bounds.filter(|_| self.show_dimensions);
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            SceneCallback {
                view_proj,
                eye: self.camera.eye(),
                highlight: self.hover_highlight_block.unwrap_or(self.highlight),
                xray_solo_block: solo.unwrap_or(NO_HIGHLIGHT),
                cut_y_min: layers.map_or(f32::NEG_INFINITY, |[min, _]| min as f32),
                cut_y_max: layers.map_or(f32::INFINITY, |[_, max]| max as f32 + 1.0),
                guide_y: layers
                    .filter(|_| self.cutaway.guide)
                    .map_or(f32::NEG_INFINITY, |[_, max]| max as f32),
                terrain_preview,
                preview_cut,
                comparison,
                ao_enabled: self.ao_enabled,
                atmosphere,
                bloom_enabled: self.bloom_enabled
                    && layers.is_none()
                    && solo.is_none()
                    && preview_cut.is_none(),
                water_time: 0.0,
                brush_mesh: std::sync::Arc::clone(&self.brush_preview.vertices),
                ghost_mesh: Arc::clone(&self.viewport_edit.ghost),
                ghost_time: (now % 2500.0) as f32,
                ground_y: bounds.map_or(0.0, |b| b.min.y as f32),
                grid_radius: (self.camera.distance * 3.0).max(64.0),
                grid_color: pal.text_weak,
                boxes,
                gizmos: gizmos.geometry(&pal),
                rulers,
            },
        ));
        self.brush_preview
            .paint_outline(ui.painter(), rect, view_proj, pal.hover_outline);
        gizmos.labels(ui.painter(), rect, view_proj, &pal);
        if let Some(bounds) = rulers {
            let clip = rect.with_min_x(split.unwrap_or(rect.left()));
            paint_dimensions(
                &ui.painter().with_clip_rect(clip),
                rect,
                view_proj,
                bounds,
                &pal,
                self.locale.strings(),
            );
        }
        if let Some(x) = split {
            let x = x.clamp(rect.left(), (rect.right() - 1.0).max(rect.left()));
            let painter = ui.painter().with_clip_rect(rect);
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.5, pal.accent),
            );
            painter.circle_filled(egui::pos2(x, rect.center().y), 5.0, pal.accent);
        }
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
        if let Some(cell) = self.diagnostic_hover {
            let t = now as f32 * 5.0;
            let center = cell.as_vec3() + Vec3::splat(0.5);
            let radius = 0.7 + 0.14 * t.sin();
            let points: Vec<_> = (0..=40)
                .map(|index| {
                    let angle = index as f32 * std::f32::consts::TAU / 40.0;
                    screen_pos(
                        rect,
                        view_proj,
                        center + Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius),
                    )
                })
                .collect();
            for pair in points.windows(2) {
                if let [Some(a), Some(b)] = pair {
                    ui.painter().line_segment([*a, *b], (2.0, pal.accent));
                }
            }
            ctx.request_repaint();
        }
        if let Some(pos) = pointer {
            let caption = if let Some(sel) = self
                .selection
                .filter(|_| self.selecting && self.tool == Tool::Select)
            {
                Some(selection_size(sel, self.locale.strings()))
            } else if now < self.brush_size_until && self.tool.uses_brush() {
                Some(brush_label(self.tool_options.brush.radius))
            } else {
                guide
                    .and_then(BrushGuide::length)
                    .map(|length| format!("{length}{}", self.locale.strings().blocks_unit))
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
        if let Some((start, cells)) = &self.live_flash {
            let t = ((now - start) / 0.35) as f32;
            if t < 1.0 {
                let alpha = (1.0 - t).clamp(0.0, 1.0);
                for &cell in cells {
                    if let Some(pos) =
                        screen_pos(rect, view_proj, cell.as_vec3() + Vec3::splat(0.5))
                    {
                        ui.painter().circle_stroke(
                            pos,
                            3.0 + t * 8.0,
                            (1.5, pal.accent.gamma_multiply(alpha)),
                        );
                    }
                }
                ctx.request_repaint();
            } else {
                self.live_flash = None;
            }
        }
        self.cursor_hud
            .show(ui, rect, sample, &mut self.thumbs, self.locale, &pal);
        self.drag_drop_overlay(&ctx, rect, &pal);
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

    fn drag_drop_overlay(&self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        let hovered = ctx.input(|i| i.raw.hovered_files.clone());
        if hovered.is_empty() {
            return;
        }
        let is_schem = hovered.iter().any(|f| {
            f.path
                .as_ref()
                .and_then(|p| p.extension())
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    e.eq_ignore_ascii_case("schem") || e.eq_ignore_ascii_case("litematic")
                })
        });
        let s = self.locale.strings();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("drag_drop_overlay"),
        ));
        painter.rect_filled(rect, 0, Color32::from_black_alpha(140));
        if is_schem && self.project.world.is_some() {
            let (left, right) = rect.split_left_right_at_fraction(0.5);
            for (zone, label) in [
                (left.shrink(16.0), s.drop_open_project),
                (right.shrink(16.0), s.drop_load_template),
            ] {
                painter.rect_filled(zone, 12, pal.card_elevated.gamma_multiply(0.92));
                painter.rect_stroke(zone, 12, (2.0, pal.accent), egui::StrokeKind::Inside);
                painter.text(
                    zone.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(16.0),
                    pal.text,
                );
            }
        } else {
            let box_rect = rect.shrink(24.0);
            painter.rect_stroke(box_rect, 12, (2.0, pal.accent), egui::StrokeKind::Inside);
            painter.text(
                box_rect.center(),
                egui::Align2::CENTER_CENTER,
                s.drop_here,
                egui::FontId::proportional(18.0),
                pal.text,
            );
        }
    }

    fn cutaway_controls(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette, bounds: IBox) {
        let s = self.locale.strings();
        let lo = bounds.min.y;
        let hi = bounds.max.y;
        let cut = &mut self.cutaway;
        let reset = !cut.active();
        let mut range = cut.range.unwrap_or([lo, hi]).map(|y| y.clamp(lo, hi));
        if reset {
            range = [lo, hi];
        }
        ui_kit::floating(
            ctx,
            "y_cutaway",
            rect.right_center() - egui::vec2(12.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            rect,
            pal,
            |ui| {
                ui.checkbox(&mut cut.enabled, s.cutaway);
                ui.checkbox(&mut cut.guide, s.builder_guide);
                if self.xray_solo_block.is_some() && ui.button(s.clear_isolation).clicked() {
                    self.xray_solo_block = None;
                }
                if !cut.active() {
                    return;
                }
                ui.horizontal(|ui| {
                    let (track, response) =
                        ui.allocate_exact_size(egui::vec2(24.0, 104.0), Sense::click_and_drag());
                    let track = track.shrink2(egui::vec2(0.0, 6.0));
                    let span = (f64::from(hi) - f64::from(lo)).max(1.0);
                    let y_at = |layer| {
                        track.bottom()
                            - ((f64::from(layer) - f64::from(lo)) / span) as f32 * track.height()
                    };
                    if let Some(pointer) = response.interact_pointer_pos() {
                        let fraction =
                            ((track.bottom() - pointer.y) / track.height()).clamp(0.0, 1.0);
                        let y = (f64::from(lo) + f64::from(fraction) * span).round() as i32;
                        if response.drag_started() || response.clicked() {
                            let upper = (pointer.y - y_at(range[1])).abs();
                            let lower = (pointer.y - y_at(range[0])).abs();
                            cut.dragging = Some(usize::from(
                                upper < lower || (upper == lower && y >= range[1]),
                            ));
                        }
                        if let Some(handle) = cut.dragging {
                            if response.dragged() || response.clicked() {
                                range[handle] = if handle == 0 {
                                    y.clamp(lo, range[1])
                                } else {
                                    y.clamp(range[0], hi)
                                };
                            }
                        }
                    }
                    if response.drag_stopped() || response.clicked() {
                        cut.dragging = None;
                    }
                    let x = track.center().x;
                    ui.painter().line_segment(
                        [egui::pos2(x, track.top()), egui::pos2(x, track.bottom())],
                        (2.0, pal.border),
                    );
                    ui.painter().line_segment(
                        [egui::pos2(x, y_at(range[0])), egui::pos2(x, y_at(range[1]))],
                        (3.0, pal.accent),
                    );
                    for y in range {
                        ui.painter()
                            .circle_filled(egui::pos2(x, y_at(y)), 5.0, pal.accent);
                    }
                    ui.vertical(|ui| {
                        ui.label(s.cutaway_max);
                        let min = range[0];
                        ui.add(egui::DragValue::new(&mut range[1]).range(min..=hi));
                        ui.label(s.cutaway_min);
                        let max = range[1];
                        ui.add(egui::DragValue::new(&mut range[0]).range(lo..=max));
                    });
                });
                if cut.guide {
                    let (up, down) = if ctx.egui_wants_keyboard_input() {
                        (false, false)
                    } else {
                        ctx.input(|i| {
                            (
                                i.key_pressed(egui::Key::PageUp),
                                i.key_pressed(egui::Key::PageDown),
                            )
                        })
                    };
                    let up = ui
                        .add_enabled(range[1] < hi, egui::Button::new(s.layer_up))
                        .clicked()
                        || up;
                    let down = ui
                        .add_enabled(range[1] > lo, egui::Button::new(s.layer_down))
                        .clicked()
                        || down;
                    range[1] = range[1]
                        .saturating_add(i32::from(up) - i32::from(down))
                        .clamp(lo, hi);
                    range[0] = range[0].min(range[1]);
                }
            },
        );
        cut.range = Some(range);
        if cut.guide {
            let y = range[1];
            if cut
                .counts
                .as_ref()
                .is_none_or(|counts| counts.revision != self.project.revision || counts.y != y)
            {
                cut.counts = Some(LayerCounts {
                    revision: self.project.revision,
                    y,
                    blocks: self
                        .project
                        .world
                        .as_ref()
                        .map_or_else(Default::default, |world| {
                            cantera_render::layer_material_counts(world, y)
                        }),
                });
            }
            if let Some(counts) = &cut.counts {
                let catalog = cantera_core::catalog::active();
                ui_kit::floating(
                    ctx,
                    "builder_materials",
                    rect.left_bottom() + egui::vec2(64.0, -12.0),
                    egui::Align2::LEFT_BOTTOM,
                    rect,
                    pal,
                    |ui| {
                        ui.strong(format!("{} · Y {y}", s.layer_materials));
                        egui::ScrollArea::vertical()
                            .max_height((rect.height() * 0.25).max(48.0))
                            .show(ui, |ui| {
                                if counts.blocks.is_empty() {
                                    ui.weak(s.empty_layers_title);
                                }
                                for (block, count) in &counts.blocks {
                                    let block = catalog
                                        .names()
                                        .display_block(&block.name(), self.locale.ui_lang());
                                    ui.label(format!("{count} × {block}"));
                                }
                            });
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

impl CanteraApp {
    fn comparison_controls(&mut self, ctx: &egui::Context, rect: Rect, pal: &Palette) {
        let s = self.locale.strings();
        ui_kit::floating(
            ctx,
            "viewport_compare",
            rect.left_bottom() + egui::vec2(12.0, -12.0),
            egui::Align2::LEFT_BOTTOM,
            rect,
            pal,
            |ui| {
                ui.menu_button(s.compare, |ui| {
                    for (mode, label) in [
                        (ComparisonMode::Off, s.compare_off),
                        (ComparisonMode::Opacity, s.original_opacity),
                        (ComparisonMode::Split, s.split_curtain),
                    ] {
                        if ui
                            .selectable_value(&mut self.comparison_mode, mode, label)
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(s.compare_original);
                if self.comparison_mode == ComparisonMode::Opacity {
                    ui.add(
                        egui::Slider::new(&mut self.original_opacity, 0.0..=100.0)
                            .max_decimals(1)
                            .suffix("%")
                            .text(s.original_opacity),
                    );
                }
            },
        );
    }

    fn comparison(&mut self, ui: &mut egui::Ui, rect: Rect, pal: &Palette) -> Comparison {
        if !self.has_original() {
            return Comparison::Off;
        }
        self.comparison_controls(ui.ctx(), rect, pal);
        match self.comparison_mode {
            ComparisonMode::Off => Comparison::Off,
            ComparisonMode::Opacity => Comparison::Opacity(self.original_opacity / 100.0),
            ComparisonMode::Split => {
                let divider = egui::lerp(rect.x_range(), self.split_x);
                let grab = Rect::from_min_max(
                    egui::pos2(divider - 9.0, rect.top()),
                    egui::pos2(divider + 9.0, rect.bottom()),
                )
                .intersect(rect);
                let response = ui
                    .interact(grab, ui.scope_id().with("split_curtain"), Sense::drag())
                    .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
                if response.dragged_by(egui::PointerButton::Primary) && rect.width() > 0.0 {
                    if let Some(pointer) = response.interact_pointer_pos() {
                        self.split_x = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                    }
                }
                Comparison::Split(self.split_x)
            }
        }
    }
}

fn paint_dimensions(
    painter: &egui::Painter,
    rect: Rect,
    view_proj: Mat4,
    bounds: IBox,
    pal: &Palette,
    s: &crate::i18n::Strings,
) {
    let mut labels: Vec<Rect> = Vec::new();
    for (([a, b], dimension), size) in dimension_rulers(bounds)
        .into_iter()
        .zip([s.dimension_width, s.dimension_height, s.dimension_length])
        .zip(bounds.size().to_array())
    {
        let clip = view_proj * a.midpoint(b).extend(1.0);
        if clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) {
            continue;
        }
        let ndc = clip.truncate() / clip.w;
        let pos = egui::pos2(
            rect.left() + (ndc.x + 1.0) * 0.5 * rect.width(),
            rect.top() + (1.0 - ndc.y) * 0.5 * rect.height(),
        );
        let text = painter.layout_no_wrap(
            format!("{dimension} {size}"),
            egui::FontId::monospace(12.0),
            pal.text,
        );
        let text_rect = Rect::from_center_size(pos, text.size());
        let chip = text_rect.expand2(egui::vec2(5.0, 2.0));
        if painter.clip_rect().contains_rect(chip)
            && !labels.iter().any(|other| other.intersects(chip))
        {
            painter.rect_filled(chip, 4.0, pal.card_elevated);
            painter.galley(text_rect.min, text, pal.text);
            labels.push(chip);
        }
    }
}

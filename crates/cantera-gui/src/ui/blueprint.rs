//! Interactive top view of one block layer.
use crate::app::CanteraApp;
use cantera_world::{IBox, IVec3};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2};

fn screen_to_cell(screen: Pos2, origin: Pos2, pan: Vec2, zoom: f32, y: i32) -> IVec3 {
    let delta = (screen - origin - pan) / zoom;
    IVec3::new(delta.x.floor() as i32, y, delta.y.floor() as i32)
}

pub(crate) struct Blueprint {
    pub open: bool,
    pan: Vec2,
    zoom: f32,
}

impl Default for Blueprint {
    fn default() -> Self {
        Self {
            open: false,
            pan: Vec2::ZERO,
            zoom: 12.0,
        }
    }
}

impl CanteraApp {
    pub(crate) fn blueprint_view(&mut self, ui: &mut egui::Ui) -> Option<IVec3> {
        let region = self
            .selection
            .map(|sel| IBox::new(sel.min(), sel.max()))
            .or_else(|| self.viewport_bounds())?;
        let world = self.project.world.as_ref()?;
        let pal = self.pal();
        let s = self.locale.strings();
        let y = self.inspect.value;
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), ui.available_height().max(80.0)),
            Sense::click_and_drag(),
        );
        let painter = ui.painter().with_clip_rect(rect);
        let state = &mut self.blueprint;
        let center = egui::vec2(
            (region.min.x as f32 + region.max.x as f32 + 1.0) * 0.5,
            (region.min.z as f32 + region.max.z as f32 + 1.0) * 0.5,
        );
        state.pan += response.drag_delta();
        if let Some(pointer) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let old_zoom = state.zoom;
            state.zoom = (old_zoom * (scroll * 0.012).exp()).clamp(1.0, 48.0);
            let anchor = pointer - rect.center();
            state.pan = anchor - (anchor - state.pan) * (state.zoom / old_zoom);
        }
        let zoom = state.zoom;
        let pan = state.pan - center * zoom;
        let screen = |x: i32, z: i32| rect.center() + pan + egui::vec2(x as f32, z as f32) * zoom;
        let cell_at = |point| screen_to_cell(point, rect.center(), pan, zoom, y);
        let min = cell_at(rect.min).max(IVec3::new(region.min.x, y, region.min.z));
        let max = cell_at(rect.max).min(IVec3::new(region.max.x, y, region.max.z));
        painter.rect_filled(rect, 4, pal.viewport_bottom);
        if region.min.y <= y && y <= region.max.y && min.cmple(max).all() {
            let mut mesh = self
                .atlas_texture
                .as_ref()
                .map(|texture| egui::Mesh::with_texture(texture.id()));
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    let block = world.get(IVec3::new(x, y, z));
                    if block.is_air() {
                        continue;
                    }
                    let tile = Rect::from_min_size(screen(x, z), Vec2::splat(zoom));
                    if let Some((mesh, faces)) =
                        mesh.as_mut().zip(self.uvs.get(block.index() as usize))
                    {
                        let [u0, v0, u1, v1] = faces[2];
                        if u1 > u0 && v1 > v0 {
                            mesh.add_rect_with_uv(
                                tile,
                                Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                                Color32::WHITE,
                            );
                            continue;
                        }
                    }
                    let [r, g, b] = cantera_render::look(block).rgb;
                    painter.rect_filled(tile, 0, Color32::from_rgb(r, g, b));
                }
            }
            if let Some(mesh) = mesh.filter(|mesh| !mesh.is_empty()) {
                painter.add(egui::Shape::mesh(mesh));
            }
            for x in (min.x..=max.x.saturating_add(1)).filter(|x| x.rem_euclid(16) == 0) {
                painter.line_segment(
                    [screen(x, min.z), screen(x, max.z.saturating_add(1))],
                    (1.0, pal.accent),
                );
            }
            for z in (min.z..=max.z.saturating_add(1)).filter(|z| z.rem_euclid(16) == 0) {
                painter.line_segment(
                    [screen(min.x, z), screen(max.x.saturating_add(1), z)],
                    (1.0, pal.accent),
                );
            }
        }
        let pos = cell_at(
            response
                .hover_pos()
                .or_else(|| response.interact_pointer_pos())?,
        );
        if !region.contains(pos) {
            return None;
        }
        let block = world.get(pos);
        let tile = Rect::from_min_size(screen(pos.x, pos.z), Vec2::splat(zoom));
        painter.rect_stroke(tile, 0, (1.0, pal.accent), egui::StrokeKind::Inside);
        let clicked = response.clicked();
        response.on_hover_ui(|ui| {
            ui.monospace(format!("({}, {}, {})", pos.x, pos.y, pos.z));
            ui.label(
                cantera_core::active_catalog()
                    .names()
                    .display_block(&block.name(), self.locale.ui_lang()),
            );
            ui.weak(s.blueprint_controls);
        });
        clicked.then_some(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_render::layer_material_counts;
    use cantera_world::{BlockId, EditedWorld, World};
    use eframe::egui::{pos2, vec2};
    use std::{collections::BTreeMap, sync::Arc};

    #[test]
    fn blueprint_screen_to_cell_roundtrips_under_pan_and_zoom() {
        let origin = pos2(300.0, 480.0);
        for pan in [vec2(-130.5, 71.0), vec2(32.75, -500.0)] {
            for zoom in [1.0, 3.25, 12.75, 48.0] {
                for (x, z) in [(-17, -1), (0, 0), (16, 31)] {
                    let screen = origin + pan + vec2(x as f32 + 0.5, z as f32 + 0.5) * zoom;
                    assert_eq!(
                        screen_to_cell(screen, origin, pan, zoom, 7),
                        IVec3::new(x, 7, z)
                    );
                }
            }
        }
    }

    #[test]
    fn layer_material_counts_match_single_y_slice() {
        let stone = BlockId::parse("stone").unwrap();
        let dirt = BlockId::parse("dirt").unwrap();
        let mut base = World::new();
        base.set_many(&[
            (IVec3::new(-17, 3, 16), stone),
            (IVec3::new(15, 3, -1), stone),
            (IVec3::new(16, 3, -1), dirt),
            (IVec3::new(15, 4, -1), dirt),
        ]);
        let mut world = EditedWorld::new(Arc::new(base));
        let edit = world.plan_set(
            cantera_world::EditKind::Paint,
            &[
                (IVec3::new(15, 3, -1), BlockId::AIR),
                (IVec3::new(15, 3, 0), dirt),
            ],
        );
        world.apply(&edit);
        let mut expected = BTreeMap::new();
        let bounds = world.bounds().unwrap();
        for x in bounds.min.x..=bounds.max.x {
            for z in bounds.min.z..=bounds.max.z {
                let block = world.get(IVec3::new(x, 3, z));
                if !block.is_air() {
                    *expected.entry(block).or_insert(0) += 1;
                }
            }
        }
        assert_eq!(layer_material_counts(&world, 3), expected);
        assert!(layer_material_counts(&world, 2).is_empty());
    }
}

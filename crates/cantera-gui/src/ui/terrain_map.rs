//! Cached 160 px topographic raster and non-destructive viewport previews.
use crate::i18n::Strings;
use crate::panels::{terrain::TerrainParams, world_tools::weather_edit};
use crate::view::render::PreviewTile;
use cantera_world::{BlockId, EditedWorld, IBox, IVec3, WeatherOpts, WorldChange};
use eframe::egui::{self, Color32, ColorImage, Sense, Vec2};
use glam::Vec3;
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{mpsc, Arc};
use std::time::Duration;

const SIDE: usize = 160;
const PREVIEW_DELAY: Duration = Duration::from_millis(160);

fn rasterize(params: &TerrainParams, offset: [f64; 2], scale: f64) -> ColorImage {
    raster(|x, z| {
        let height = params.height_at(
            (offset[0] + x as f64 * scale).floor(),
            (offset[1] + z as f64 * scale).floor(),
        );
        Some((height, params.water_surface()))
    })
}

fn raster(sample: impl Fn(usize, usize) -> Option<(i32, Option<i32>)> + Sync) -> ColorImage {
    let heights: Vec<_> = (0..SIDE * SIDE)
        .into_par_iter()
        .map(|i| sample(i % SIDE, i / SIDE))
        .collect();
    let mut image = ColorImage::filled([SIDE; 2], Color32::TRANSPARENT);
    for (i, pixel) in image.pixels_mut().iter_mut().enumerate() {
        let Some((height, water)) = heights[i] else {
            continue;
        };
        let band = height.div_euclid(8);
        let contour = (i % SIDE > 0
            && heights[i - 1].is_some_and(|(h, _)| h.div_euclid(8) != band))
            || (i >= SIDE && heights[i - SIDE].is_some_and(|(h, _)| h.div_euclid(8) != band));
        let color = elevation_color(height, water);
        *pixel = if contour {
            let [r, g, b, _] = color.gamma_multiply(0.73).to_array();
            Color32::from_rgb(r, g, b)
        } else {
            color
        };
    }
    image
}

fn elevation_color(height: i32, water: Option<i32>) -> Color32 {
    let rgb = match water {
        Some(level) if height < level.saturating_sub(6) => [34, 77, 121],
        Some(level) if height < level => [49, 125, 161],
        Some(level) if height < level.saturating_add(3) => [203, 185, 129],
        _ if height >= 88 => [232, 228, 214],
        _ if height >= 56 => [146, 130, 112],
        _ if height >= 28 => [122, 148, 84],
        _ => [84, 132, 72],
    };
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

#[derive(Clone, PartialEq)]
enum MapSource {
    Terrain(Box<TerrainParams>),
    Weather(u64, IBox),
}

#[derive(PartialEq)]
struct MapFrame {
    source: MapSource,
    offset: [f64; 2],
    scale: f64,
}

#[derive(Clone, PartialEq)]
enum PreviewSource {
    Terrain(Box<TerrainParams>),
    Weather(u64, IBox, WeatherOpts),
}

type ColumnHeights = HashMap<(i32, i32), (i32, BlockId)>;

type PreviewResult = (PreviewSource, Arc<[PreviewTile]>);

#[derive(Default)]
pub(crate) struct TerrainMap {
    offset_x: f64,
    offset_z: f64,
    scale: f64,
    frame: Option<MapFrame>,
    texture: Option<egui::TextureHandle>,
    pub live: bool,
    target: Option<(PreviewSource, f64)>,
    pending: Option<mpsc::Receiver<PreviewResult>>,
    preview: Option<PreviewResult>,
    heights: Option<(u64, ColumnHeights)>,
}

impl TerrainMap {
    pub fn terrain(&mut self, ui: &mut egui::Ui, s: &Strings, params: &mut TerrainParams) {
        self.controls(ui, s, &mut params.noise.seed);
        let size = params.size[0].max(params.size[1]);
        if self.frame.is_none() {
            self.scale = (f64::from(size) / SIDE as f64).max(0.25);
        }
        self.canvas(
            ui,
            s,
            MapSource::Terrain(Box::new(params.clone())),
            [f64::from(params.origin.x), f64::from(params.origin.z)],
        );
        self.update_preview(
            ui.ctx(),
            PreviewSource::Terrain(Box::new(params.clone())),
            None,
        );
    }

    pub fn weather(
        &mut self,
        ui: &mut egui::Ui,
        s: &Strings,
        world: &EditedWorld,
        revision: u64,
        region: IBox,
        dialog: &mut crate::panels::world_tools::WeatherDialog,
    ) {
        self.controls(ui, s, &mut dialog.seed);
        if self
            .heights
            .as_ref()
            .is_none_or(|(rev, _)| *rev != revision)
        {
            self.heights = Some((revision, column_heights(world)));
        }
        if self.frame.is_none() {
            self.scale = (f64::from(region.size().x.max(region.size().z)) / SIDE as f64).max(0.25);
        }
        self.canvas(
            ui,
            s,
            MapSource::Weather(revision, region),
            [f64::from(region.min.x), f64::from(region.min.z)],
        );
        self.update_preview(
            ui.ctx(),
            PreviewSource::Weather(revision, region, dialog.options()),
            Some(world),
        );
    }

    fn controls(&mut self, ui: &mut egui::Ui, s: &Strings, seed: &mut u64) {
        ui.strong(s.terrain_map);
        ui.horizontal_wrapped(|ui| {
            if ui.button(s.random_seed).clicked() {
                *seed = RandomState::new().hash_one(*seed);
            }
            ui.checkbox(&mut self.live, s.live_3d_preview);
        });
    }

    fn canvas(&mut self, ui: &mut egui::Ui, s: &Strings, source: MapSource, origin: [f64; 2]) {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(SIDE as f32), Sense::drag());
        let delta = response.drag_delta();
        self.offset_x -= f64::from(delta.x) * self.scale;
        self.offset_z -= f64::from(delta.y) * self.scale;
        if let Some(pointer) = response.hover_pos() {
            let scroll = f64::from(ui.input(|i| i.smooth_scroll_delta.y));
            let next = (self.scale * (-scroll * 0.008).exp()).clamp(0.0625, 4096.0);
            let anchor = pointer - rect.min;
            self.offset_x += f64::from(anchor.x) * (self.scale - next);
            self.offset_z += f64::from(anchor.y) * (self.scale - next);
            self.scale = next;
        }
        let offset = [origin[0] + self.offset_x, origin[1] + self.offset_z];
        let frame = MapFrame {
            source,
            offset,
            scale: self.scale,
        };
        if self.frame.as_ref() != Some(&frame) {
            let image = match &frame.source {
                MapSource::Terrain(params) => rasterize(params, offset, self.scale),
                MapSource::Weather(..) => {
                    let heights = self.heights.as_ref().map(|(_, heights)| heights);
                    let water = BlockId::intern("minecraft:water");
                    raster(|x, z| {
                        let x = (offset[0] + x as f64 * self.scale).floor() as i32;
                        let z = (offset[1] + z as f64 * self.scale).floor() as i32;
                        let &(y, block) = heights?.get(&(x, z))?;
                        Some(if block == water {
                            (y.saturating_sub(1), Some(y))
                        } else {
                            (y, None)
                        })
                    })
                }
            };
            if let Some(texture) = &mut self.texture {
                texture.set(image, egui::TextureOptions::NEAREST);
            } else {
                self.texture = Some(ui.ctx().load_texture(
                    "topographic map",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            self.frame = Some(frame);
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        response.on_hover_text(s.terrain_map_controls);
    }

    fn update_preview(
        &mut self,
        ctx: &egui::Context,
        source: PreviewSource,
        world: Option<&EditedWorld>,
    ) {
        if !self.live {
            self.target = None;
            self.preview = None;
            self.pending = None;
            return;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.preview = Some(result);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let now = ctx.input(|i| i.time);
        if self
            .target
            .as_ref()
            .is_none_or(|(target, _)| *target != source)
        {
            self.target = Some((source.clone(), now));
        }
        let changed = self.target.as_ref().map_or(now, |(_, changed)| *changed);
        if self.preview.as_ref().is_some_and(|(key, _)| *key == source) || self.pending.is_some() {
            return;
        }
        let remaining = PREVIEW_DELAY.as_secs_f64() - (now - changed);
        if remaining > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let world = world.cloned();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let tiles = match &source {
                PreviewSource::Terrain(params) => terrain_tiles(params),
                PreviewSource::Weather(_, region, opts) => world
                    .as_ref()
                    .map_or_else(Vec::new, |world| weather_tiles(world, *region, opts)),
            };
            let _ = tx.send((source, tiles.into()));
            ctx.request_repaint();
        });
    }

    pub fn preview_cut(&self) -> Option<IBox> {
        let (PreviewSource::Terrain(params), tiles) = self.preview.as_ref()? else {
            return None;
        };
        if !self.live || !params.clear_above || tiles.is_empty() {
            return None;
        }
        let origin = params.origin;
        Some(IBox::new(
            origin,
            IVec3::new(
                origin.x.saturating_add(params.size[0] as i32 - 1),
                i32::MAX,
                origin.z.saturating_add(params.size[1] as i32 - 1),
            ),
        ))
    }

    pub fn preview(&self) -> Arc<[PreviewTile]> {
        self.preview
            .as_ref()
            .filter(|_| self.live)
            .map_or_else(Arc::default, |(_, tiles)| Arc::clone(tiles))
    }
}

fn column_heights(world: &EditedWorld) -> ColumnHeights {
    let mut keys = world.section_keys();
    keys.sort_unstable_by_key(|key| std::cmp::Reverse(key.y));
    let mut tops = HashMap::new();
    let mut section = [BlockId::AIR; 4096];
    for key in keys {
        if !world.read_section(key, &mut section) {
            continue;
        }
        let origin = key * 16;
        for z in 0..16 {
            for x in 0..16 {
                let column = (origin.x + x, origin.z + z);
                if let std::collections::hash_map::Entry::Vacant(entry) = tops.entry(column) {
                    if let Some(top) = (0..16).rev().find_map(|y| {
                        let block = section[(x + 16 * z + 256 * y) as usize];
                        (!block.is_air()).then_some((origin.y + y, block))
                    }) {
                        entry.insert(top);
                    }
                }
            }
        }
    }
    tops
}

fn terrain_tiles(params: &TerrainParams) -> Vec<PreviewTile> {
    let step = params.size[0].max(params.size[1]).div_ceil(64).max(1);
    let mut tiles = Vec::new();
    let top_pattern = params.top.to_pattern().ok();
    let water_id = BlockId::intern("minecraft:water");
    for z in (0..params.size[1]).step_by(step as usize) {
        for x in (0..params.size[0]).step_by(step as usize) {
            let x0 = f64::from(params.origin.x) + f64::from(x);
            let z0 = f64::from(params.origin.z) + f64::from(z);
            let height = params.height_at(x0, z0);
            let water = params.water_surface();
            let top = water.map_or(height, |level| level.max(height));
            if top < params.origin.y {
                continue;
            }
            let min = Vec3::new(x0 as f32, params.origin.y as f32, z0 as f32);
            let block = if top > height {
                Some(water_id)
            } else {
                top_pattern
                    .as_ref()
                    .map(|pattern| pattern.at(IVec3::new(x0 as i32, height, z0 as i32)))
            };
            let color = block.map_or_else(
                || elevation_color(height, water),
                |block| {
                    let [r, g, b] = cantera_render::look(block).rgb;
                    Color32::from_rgb(r, g, b)
                },
            );
            let dx = step.min(params.size[0] - x);
            let dz = step.min(params.size[1] - z);
            tiles.push(PreviewTile {
                min,
                max: Vec3::new(min.x + dx as f32, top as f32 + 1.01, min.z + dz as f32),
                color,
            });
        }
    }
    tiles
}

fn weather_tiles(world: &EditedWorld, region: IBox, opts: &WeatherOpts) -> Vec<PreviewTile> {
    let Ok((edit, _)) = weather_edit(world, region, opts) else {
        return Vec::new();
    };
    edit.changes
        .into_iter()
        .filter_map(|change| {
            let (region, block) = match change {
                WorldChange::Cell { pos, after, .. } => (IBox::new(pos, pos), after),
                WorldChange::Box { region, after, .. } => (region, after),
                WorldChange::Entity { .. } => return None,
            };
            if block.is_air() {
                return None;
            }
            let height = if block.name().starts_with("minecraft:snow[") {
                0.125
            } else {
                1.0
            };
            let y = region.max.y as f32 + height + 0.015;
            let [r, g, b] = cantera_render::look(block).rgb;
            Some(PreviewTile {
                min: Vec3::new(
                    region.min.x as f32,
                    region.min.y as f32,
                    region.min.z as f32,
                ),
                max: Vec3::new(region.max.x as f32 + 1.0, y, region.max.z as f32 + 1.0),
                color: Color32::from_rgb(r, g, b),
            })
        })
        .take(16_384)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_preview_image_matches_world_height_function_and_water_level() {
        let params = TerrainParams {
            base: 16,
            amplitude: 32.0,
            water_level: Some(16),
            ..TerrainParams::default()
        };
        let image = rasterize(&params, [-80.0, -80.0], 1.0);
        let noise = params.noise.grid(-80, -80, SIDE, SIDE);
        let mut wet = 0;
        for z in 0..SIDE {
            for x in 0..SIDE {
                let height = (16.0 + f64::from(noise[x * SIDE + z]) * 32.0).round() as i32;
                let color = image.pixels()[z * SIDE + x];
                let water = color.b() > color.g() && color.b() > color.r();
                assert_eq!(water, height < 16, "at {x}, {z}");
                wet += usize::from(water);
            }
        }
        assert!(wet > 0 && wet < SIDE * SIDE);
    }
}

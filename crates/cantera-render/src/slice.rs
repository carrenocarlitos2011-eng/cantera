//! A flat map of one layer, drawn straight from the blocks without meshing
//! or a GPU: what a plan drawing of a floor looks like.

use crate::look::look;
use crate::overlay::{self, IssueMarker};
use crate::raster::{light_rgb, over, Image};
use crate::view::{camera_with_aspect, View};
use crate::{Options, RenderError};
use cantera_world::{BlockId, EditedWorld, IBox, World};
use glam::{IVec3, Vec3};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// Count the visible block states in just one Y layer, including pending edits.
pub fn layer_material_counts(world: &EditedWorld, y: i32) -> BTreeMap<BlockId, u64> {
    let mut counts = BTreeMap::new();
    let start = y.rem_euclid(16) as usize * 256;
    let mut section = [BlockId::AIR; 4096];
    for key in world
        .section_keys()
        .into_iter()
        .filter(|k| k.y == y.div_euclid(16))
    {
        if world.read_section(key, &mut section) {
            for &block in &section[start..start + 256] {
                if !block.is_air() {
                    *counts.entry(block).or_insert(0) += 1;
                }
            }
        }
    }
    counts
}

/// The blocks at height `y` seen from above, `width` x `height` pixels.
/// `region` limits the x/z area drawn (default: everything the world has at
/// any height).
#[allow(clippy::too_many_arguments)]
pub fn slice_image(
    world: &World,
    y: i32,
    region: Option<IBox>,
    width: u32,
    height: u32,
    background: [u8; 4],
    grid: bool,
    markers: &[IssueMarker],
) -> Result<Image, RenderError> {
    slice_with_options(
        world,
        y,
        &Options {
            region,
            width,
            height,
            background,
            grid,
            markers: markers.to_vec(),
            ..Options::default()
        },
    )
}

/// A layer image using the capture's framing, lighting and overlays.
pub fn slice_with_options(world: &World, y: i32, opts: &Options) -> Result<Image, RenderError> {
    let (width, height) = (opts.width, opts.height);
    let background = if opts.background[3] == 0 {
        [0; 4]
    } else {
        opts.background
    };
    crate::check_size(width, height)?;
    let area = match (opts.region, world.bounds()) {
        (Some(r), _) => r,
        (None, Some(b)) => b,
        (None, None) => return Err(RenderError::Empty),
    };
    let layer = IBox::new(
        IVec3::new(area.min.x, y, area.min.z),
        IVec3::new(area.max.x, y, area.max.z),
    );
    let cam = camera_with_aspect(&View::Top, &layer, width, height, opts.framing_aspect);
    let inv = cam.view_proj.inverse();
    let ppb = cam.pixels_per_block;
    let (w, h) = (width as usize, height as usize);
    let lighting = opts.lighting.map(|l| (l.faces()[2], l.clay_mix));
    let mut rgba = vec![0u8; w * h * 4];
    rgba.par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(py, row)| {
            for px in 0..w {
                let ndc = Vec3::new(
                    (px as f32 + 0.5) / w as f32 * 2.0 - 1.0,
                    1.0 - (py as f32 + 0.5) / h as f32 * 2.0,
                    0.5,
                );
                let p = inv.project_point3(ndc);
                let (fx, fz) = (p.x.floor(), p.z.floor());
                let cell = IVec3::new(fx as i32, y, fz as i32);
                let inside = cell.x >= area.min.x
                    && cell.x <= area.max.x
                    && cell.z >= area.min.z
                    && cell.z <= area.max.z;
                let mut c = background;
                if inside {
                    let l = look(world.get(cell));
                    if !l.invisible {
                        let mut rgb = l.rgb.map(f32::from);
                        // Thin dark lines between blocks once they are big enough.
                        if ppb >= 8.0 {
                            let (ux, uz) = (p.x - fx, p.z - fz);
                            let edge = 1.0 / ppb;
                            if ux < edge || uz < edge {
                                rgb = rgb.map(|v| v * 0.82);
                            }
                        }
                        let mut rgb = rgb.map(|v| v.round() as u8);
                        if let Some((light, clay)) = lighting {
                            light_rgb(&mut rgb, light, clay);
                        }
                        over(&mut c, [rgb[0], rgb[1], rgb[2], l.alpha]);
                    }
                }
                row[px * 4..px * 4 + 4].copy_from_slice(&c);
            }
        });
    let mut img = Image {
        width,
        height,
        rgba,
    };
    if opts.grid {
        overlay::grid(&mut img, &cam, &layer, y as f32, true);
    }
    let here: Vec<IssueMarker> = opts
        .markers
        .iter()
        .filter(|m| m.region.min.y - 1 <= y && y <= m.region.max.y + 1)
        .cloned()
        .collect();
    if !here.is_empty() {
        overlay::markers(&mut img, &cam, &here);
    }
    Ok(img)
}

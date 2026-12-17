use super::{cube, dynamic::DynamicTextures, EntityData};
use crate::assets::Layers;
use crate::model::BakedModel;
use glam::{Mat4, Vec3};
use image::RgbaImage;
use std::hash::{Hash, Hasher};

pub(crate) fn pattern_texture(name: &str) -> Option<String> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return None;
    }
    Some(format!("entity/banner/{name}"))
}
fn load(layers: &mut Layers, texture: &str) -> Option<RgbaImage> {
    let bytes = layers.read(&format!("assets/minecraft/textures/{texture}.png"))?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    (image.dimensions() == (64, 64)).then_some(image)
}
fn overlay(image: &mut RgbaImage, source: &RgbaImage, mask: &RgbaImage, color: &str) {
    let rgb = super::sign::dye_color(color);
    let dye = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
    for ((out, base), mask) in image.pixels_mut().zip(source.pixels()).zip(mask.pixels()) {
        let alpha = u32::from(mask[3]);
        for i in 0..3 {
            let tinted = (u32::from(base[i]) * u32::from(dye[i]) + 127) / 255;
            out[i] = ((tinted * alpha + u32::from(out[i]) * (255 - alpha) + 127) / 255) as u8;
        }
    }
}
pub(crate) fn bake(
    state: &str,
    data: &EntityData,
    layers: &mut Layers,
    dynamic: &DynamicTextures,
    mut warn: impl FnMut(String),
) -> Option<BakedModel> {
    let source = load(layers, "entity/banner_base")?;
    let mask = load(layers, "entity/banner/base")?;
    let id = crate::blockstate::base_id(state)
        .strip_prefix("minecraft:")
        .unwrap_or(crate::blockstate::base_id(state));
    let wall = id.ends_with("_wall_banner");
    let color = data.base_color.as_deref().unwrap_or_else(|| {
        id.strip_suffix(if wall { "_wall_banner" } else { "_banner" })
            .unwrap_or("white")
    });
    let mut image = source.clone();
    overlay(&mut image, &source, &mask, color);
    for (pattern, color) in data.patterns.iter().take(16) {
        let texture = pattern_texture(pattern);
        if let Some(mask) = texture.as_deref().and_then(|t| load(layers, t)) {
            overlay(&mut image, &source, &mask, color);
        } else {
            warn(format!("banner pattern {pattern}"));
        }
    }
    let mut hash = rustc_hash::FxHasher::default();
    image.dimensions().hash(&mut hash);
    image.as_raw().hash(&mut hash);
    let texture = dynamic.insert(hash.finish(), image);
    let transform = if wall {
        super::facing(state)
    } else {
        let props = crate::blockstate::properties(state);
        let rotation = props
            .get("rotation")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0)
            % 16;
        Mat4::from_translation(Vec3::splat(0.5))
            * Mat4::from_rotation_y(-(rotation as f32) * std::f32::consts::TAU / 16.)
            * Mat4::from_translation(Vec3::splat(-0.5))
    };
    let z = if wall { 14. } else { 7. };
    let bottom = if wall { -24. } else { 2. };
    let mut boxes = vec![
        cube([-2., bottom, z], [20., 40., 1.], (0, 0), &texture),
        cube([-2., bottom + 38., z], [20., 2., 2.], (0, 42), &texture),
    ];
    if !wall {
        boxes.push(cube([7., 0., 7.], [2., 42., 2.], (44, 0), &texture));
    }
    Some(super::model(&boxes, transform))
}

/// Composites the 20x40 front face of a banner as tight RGBA bytes for UI previews.
pub(crate) fn preview_rgba(
    base_color: &str,
    patterns: &[(&str, &str)],
    layers: &mut Layers,
) -> Option<Vec<u8>> {
    let source = load(layers, "entity/banner_base")?;
    let base_mask = load(layers, "entity/banner/base")?;
    let mut out = vec![0u8; 20 * 40 * 4];
    for y in 0..40u32 {
        for x in 0..20u32 {
            let p = source.get_pixel(x + 1, y + 1).0;
            let dst = &mut out[((y * 20 + x) * 4) as usize..][..4];
            dst.copy_from_slice(&p);
        }
    }
    overlay_crop(&mut out, &source, &base_mask, base_color);
    for &(pattern, color) in patterns.iter().take(16) {
        if let Some(mask) = pattern_texture(pattern)
            .as_deref()
            .and_then(|t| load(layers, t))
        {
            overlay_crop(&mut out, &source, &mask, color);
        }
    }
    Some(out)
}

fn overlay_crop(out: &mut [u8], source: &RgbaImage, mask: &RgbaImage, color: &str) {
    let rgb = super::sign::dye_color(color);
    let dye = [(rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff];
    for y in 0..40u32 {
        for x in 0..20u32 {
            let base = source.get_pixel(x + 1, y + 1).0;
            let alpha = u32::from(mask.get_pixel(x + 1, y + 1).0[3]);
            let dst = &mut out[((y * 20 + x) * 4) as usize..][..4];
            for i in 0..3 {
                let tinted = (u32::from(base[i]) * dye[i] + 127) / 255;
                dst[i] = ((tinted * alpha + u32::from(dst[i]) * (255 - alpha) + 127) / 255) as u8;
            }
            dst[3] = 255;
        }
    }
}

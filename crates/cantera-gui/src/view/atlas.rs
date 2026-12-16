//! Packs native-size textures into a padded RGBA atlas with mipmaps.
//! Wrapped margins and aligned rectangles prevent filtering across textures.

use super::shape::tint_of;
pub use cantera_core::mesh::Texture;
use cantera_core::model::{BakedModel, BakedQuad};
use cantera_core::{BlockFaces, FaceTexture};
use std::collections::HashMap;
use std::sync::Arc;

/// Model textures by the name model files give them.
pub type Sprites = HashMap<Arc<str>, Arc<FaceTexture>>;

pub use cantera_core::atlas::{Atlas, MAX_SIDE};

/// Side of the flat-color tiles used when a block has no texture.
const FLAT_TILE: u32 = 16;

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn is_water(id: &str) -> bool {
    matches!(
        cantera_core::blockstate::base_id(id),
        "water" | "minecraft:water"
    )
}

fn preview_tint(id: &str) -> Option<([u8; 3], [bool; 6])> {
    if is_water(id) {
        Some(([63, 118, 228], [true; 6]))
    } else {
        tint_of(id)
    }
}

/// Atlas key of face `i` of block `id` whose texture is `key`: tinted
/// faces get their own slot, since the same texture is plain elsewhere.
fn face_key(id: &str, i: usize, key: &str) -> String {
    match preview_tint(id) {
        Some((rgb, on)) if on[i] => format!("{key}{}", hex(rgb)),
        _ => key.to_string(),
    }
}

/// Atlas keys of a block's six faces: its textures when known, else `rgb`
/// as a flat tile.
pub fn block_keys(id: &str, faces: Option<&BlockFaces>, rgb: [u8; 3]) -> [String; 6] {
    match faces {
        Some(f) => std::array::from_fn(|i| face_key(id, i, &f.faces[i].key)),
        None => std::array::from_fn(|_| hex(rgb)),
    }
}

/// The tiles [`block_keys`] names for a block, tints applied; flat color
/// blocks need no tile of their own beyond [`flat_tile`].
pub fn block_tiles(id: &str, faces: &BlockFaces) -> Vec<(String, Texture)> {
    let tint = preview_tint(id);
    (0..6)
        .map(|i| {
            let face = &faces.faces[i];
            let mut texture = match tint {
                Some((rgb, on)) if on[i] => multiply(&face.image, rgb),
                _ => face.image.clone(),
            };
            if is_water(id) {
                // The preview uses cutout, not sorted fluid transparency.
                // Treat water as an opaque static cube so no texels vanish.
                for pixel in &mut texture.rgba {
                    pixel[3] = 255;
                }
            }
            (face_key(id, i, &face.key), texture)
        })
        .collect()
}

/// `texture` with every pixel's color multiplied by `rgb / 255`.
fn multiply(texture: &Texture, rgb: [u8; 3]) -> Texture {
    let scale = |c: u8, m: u8| ((u32::from(c) * u32::from(m) + 127) / 255) as u8;
    Texture {
        width: texture.width,
        height: texture.height,
        rgba: texture
            .rgba
            .iter()
            .map(|p| {
                [
                    scale(p[0], rgb[0]),
                    scale(p[1], rgb[1]),
                    scale(p[2], rgb[2]),
                    p[3],
                ]
            })
            .collect(),
    }
}

/// The texture of a client-model quad of block `id`, and its atlas key:
/// tinted quads get their own slot, like tinted faces.
fn model_sprite<'a>(
    id: &str,
    q: &BakedQuad,
    sprites: &'a Sprites,
) -> Option<(String, &'a FaceTexture, Option<[u8; 3]>)> {
    let sprite = sprites.get(&q.texture)?;
    let tint = q.tint.and(preview_tint(id)).map(|(rgb, _)| rgb);
    let key = match tint {
        Some(rgb) => format!("{}{}", sprite.key, hex(rgb)),
        None => sprite.key.clone(),
    };
    Some((key, sprite, tint))
}

/// Atlas key of each quad of a block's client model; `rgb` flat when its
/// texture is missing.
pub fn model_keys(id: &str, model: &BakedModel, sprites: &Sprites, rgb: [u8; 3]) -> Vec<String> {
    model
        .quads
        .iter()
        .map(|q| model_sprite(id, q, sprites).map_or_else(|| hex(rgb), |(key, ..)| key))
        .collect()
}

/// The tiles [`model_keys`] names, tints applied.
pub fn model_tiles(id: &str, model: &BakedModel, sprites: &Sprites) -> Vec<(String, Texture)> {
    model
        .quads
        .iter()
        .filter_map(|q| model_sprite(id, q, sprites))
        .map(|(key, sprite, tint)| {
            let texture = match tint {
                Some(rgb) => multiply(&sprite.image, rgb),
                None => sprite.image.clone(),
            };
            (key, texture)
        })
        .collect()
}

/// A solid tile for a flat color, keyed `#rrggbb`.
pub fn flat_tile(rgb: [u8; 3]) -> (String, Texture) {
    let n = FLAT_TILE;
    let texture = Texture {
        width: n,
        height: n,
        rgba: vec![[rgb[0], rgb[1], rgb[2], 255]; (n * n) as usize],
    };
    (hex(rgb), texture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_core::BlockTable;

    fn solid(n: u32, rgba: [u8; 4]) -> Texture {
        Texture {
            width: n,
            height: n,
            rgba: vec![rgba; (n * n) as usize],
        }
    }

    fn px(a: &Atlas, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * a.side + x) * 4) as usize;
        a.rgba[i..i + 4].try_into().unwrap()
    }

    /// First pixel of a key's texture (inside the margin).
    fn slot_origin(a: &Atlas, key: &str) -> (u32, u32) {
        let uv = a.uv(key).unwrap();
        let x = (uv[0] * a.side as f32).round() as u32;
        let y = (uv[1] * a.side as f32).round() as u32;
        (x, y)
    }

    #[test]
    fn atlas_accepts_entity_and_dynamic_textures() {
        let rectangular = Texture {
            width: 128,
            height: 64,
            rgba: vec![[4, 8, 12, 255]; 128 * 64],
        };
        let a = Atlas::build(vec![
            ("entity/chest/normal".into(), rectangular),
            ("cantera:dyn/test".into(), solid(64, [9, 8, 7, 255])),
        ]);
        for key in ["entity/chest/normal", "cantera:dyn/test"] {
            let (x, y) = slot_origin(&a, key);
            assert_eq!(px(&a, x, y)[3], 255);
        }
    }

    #[test]
    fn atlas_grows_when_full() {
        let one = Atlas::build(vec![("0".into(), solid(16, [1; 4]))]);
        let many = Atlas::build(
            (0..25)
                .map(|i| (i.to_string(), solid(16, [i as u8; 4])))
                .collect(),
        );
        assert!(many.side > one.side);
        for i in 0..25 {
            assert!(many.uv(&i.to_string()).is_some());
        }
    }

    #[test]
    fn identical_keys_share_one_slot() {
        let a = Atlas::build(vec![
            ("a".into(), solid(16, [1, 1, 1, 255])),
            ("b".into(), solid(16, [2, 2, 2, 255])),
            ("a".into(), solid(16, [1, 1, 1, 255])),
        ]);
        assert_eq!(a.len(), 2);
        assert_ne!(a.uv("a"), a.uv("b"));
        assert!(a.uv("c").is_none());
    }

    #[test]
    fn margin_wraps_the_texture() {
        let (pa, pb, pc, pd) = (
            [10, 0, 0, 255],
            [20, 0, 0, 255],
            [30, 0, 0, 255],
            [40, 0, 0, 128],
        );
        let checker = Texture {
            width: 2,
            height: 2,
            rgba: vec![pa, pb, pc, pd],
        };
        let a = Atlas::build(vec![("c".into(), checker)]);
        assert_eq!(a.tile, 2);
        let (x, y) = slot_origin(&a, "c");
        assert_eq!(px(&a, x, y), pa);
        assert_eq!(px(&a, x + 1, y), pb);
        assert_eq!(px(&a, x - 1, y), pb, "left margin is the right column");
        assert_eq!(px(&a, x, y - 1), pc, "top margin is the bottom row");
        assert_eq!(
            px(&a, x - 1, y - 1),
            pd,
            "corner; the alpha is kept for cutouts"
        );
        assert_eq!(px(&a, x + 2, y + 2), pa, "bottom-right margin wraps");
    }

    #[test]
    fn mip_levels_never_mix_textures() {
        let colors: Vec<[u8; 4]> = (0..5).map(|i| [i * 50, 255 - i * 50, 7, 255]).collect();
        let a = Atlas::build(
            colors
                .iter()
                .enumerate()
                .map(|(i, c)| (format!("t{i}"), solid(16, *c)))
                .collect(),
        );
        assert_eq!(a.tile, 16);
        assert_eq!(a.levels(), 5, "16, 8, 4, 2, 1 px");
        for (level, img) in std::iter::once(&a.rgba).chain(&a.mips).enumerate() {
            let side = a.side >> level;
            assert_eq!(img.len(), (side * side * 4) as usize);
            for (i, c) in colors.iter().enumerate() {
                let uv = a.uv(&format!("t{i}")).unwrap();
                let tile = a.tile >> level;
                // The whole cell, margin included.
                let half = tile as f32 / 2.0;
                let x0 = (uv[0] * side as f32 - half).round() as u32;
                let y0 = (uv[1] * side as f32 - half).round() as u32;
                for y in y0..y0 + tile * 2 {
                    for x in x0..x0 + tile * 2 {
                        let at = ((y * side + x) * 4) as usize;
                        assert_eq!(&img[at..at + 4], c, "level {level} texture {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn entity_texture_keeps_native_size() {
        let mut wide = Texture {
            width: 128,
            height: 64,
            rgba: vec![[0, 0, 255, 255]; 128 * 64],
        };
        wide.rgba[127] = [255, 0, 0, 255];
        let a = Atlas::build(vec![
            ("square".into(), solid(64, [1, 2, 3, 255])),
            ("wide".into(), wide),
        ]);
        for (key, width, height) in [("square", 64, 64), ("wide", 128, 64)] {
            let uv = a.uv(key).unwrap();
            assert_eq!(((uv[2] - uv[0]) * a.side as f32) as u32, width);
            assert_eq!(((uv[3] - uv[1]) * a.side as f32) as u32, height);
        }
        let (x, y) = slot_origin(&a, "wide");
        assert_eq!(px(&a, x + 127, y), [255, 0, 0, 255]);
    }

    #[test]
    fn mixed_sizes_do_not_overlap() {
        let sizes = [(16, 16), (64, 64), (128, 64), (64, 32), (24, 19)];
        let a = Atlas::build(
            sizes
                .iter()
                .enumerate()
                .map(|(i, &(width, height))| {
                    (
                        i.to_string(),
                        Texture {
                            width,
                            height,
                            rgba: vec![[i as u8, 0, 0, 255]; (width * height) as usize],
                        },
                    )
                })
                .collect(),
        );
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let (x, y) = slot_origin(&a, &i.to_string());
            for yy in y..y + h {
                for xx in x..x + w {
                    assert_eq!(px(&a, xx, yy), [i as u8, 0, 0, 255]);
                }
            }
            let u = a.uv(&i.to_string()).unwrap();
            for j in 0..i {
                let v = a.uv(&j.to_string()).unwrap();
                assert!(u[2] <= v[0] || v[2] <= u[0] || u[3] <= v[1] || v[3] <= u[1]);
            }
        }
    }

    #[test]
    #[should_panic(expected = "native textures do not fit")]
    fn atlas_fails_explicitly_when_full() {
        Atlas::build_with_max(
            (0..40)
                .map(|i| (i.to_string(), solid(64, [1; 4])))
                .collect(),
            256,
        );
    }

    #[test]
    fn missing_faces_use_table_color() {
        let table = BlockTable::from_json(
            r#"{"format":1,"generated_from":["1.20"],"blocks":[
            {"id":"minecraft:red_wool","rgb":[160,39,34],"added":"1.20"}]}"#,
        )
        .unwrap();
        let rgb = table.get("minecraft:red_wool").unwrap().rgb;
        let keys = block_keys("minecraft:red_wool", None, rgb);
        assert_eq!(keys, std::array::from_fn(|_| "#a02722".to_string()));
        let (key, tex) = flat_tile([160, 39, 34]);
        assert_eq!(key, "#a02722");
        assert_eq!((tex.width, tex.height), (16, 16));
        assert!(tex.rgba.iter().all(|p| *p == [160, 39, 34, 255]));
    }

    fn faces_of(gray: u8) -> BlockFaces {
        BlockFaces {
            faces: std::array::from_fn(|i| {
                std::sync::Arc::new(cantera_core::FaceTexture {
                    key: format!("t{i}"),
                    image: solid(2, [gray, gray, gray, 255]),
                })
            }),
        }
    }

    #[test]
    fn tinted_faces_get_their_own_slot_and_color() {
        let faces = faces_of(200);
        let tiles = block_tiles("minecraft:grass_block[snowy=false]", &faces);
        let keys = block_keys("minecraft:grass_block[snowy=false]", Some(&faces), [0; 3]);
        assert_eq!(tiles.iter().map(|t| t.0.clone()).collect::<Vec<_>>(), keys);
        // Only the top (+Y, index 2) is tinted.
        assert_eq!(keys[2], "t2#91bd59");
        assert_eq!(keys[0], "t0");
        assert_eq!(tiles[0].1.rgba[0], [200, 200, 200, 255]);
        let tinted = tiles[2].1.rgba[0];
        assert_eq!(tinted, [114, 148, 70, 255]);
    }

    #[test]
    fn water_tile_is_blue_and_opaque_even_with_transparent_source() {
        let faces = BlockFaces {
            faces: std::array::from_fn(|_| {
                std::sync::Arc::new(cantera_core::FaceTexture {
                    key: "water_still".into(),
                    image: solid(2, [200, 200, 200, 60]),
                })
            }),
        };
        let tiles = block_tiles("minecraft:water[level=0]", &faces);
        assert!(tiles
            .iter()
            .all(|(_, texture)| texture.rgba[0] == [49, 93, 179, 255]));
    }

    #[test]
    fn untinted_blocks_keep_their_texture_keys() {
        let faces = faces_of(50);
        let keys = block_keys("minecraft:stone", Some(&faces), [0; 3]);
        assert_eq!(keys, std::array::from_fn(|i| format!("t{i}")));
        let tiles = block_tiles("minecraft:stone", &faces);
        assert!(tiles.iter().all(|t| t.1.rgba[0] == [50, 50, 50, 255]));
    }

    #[test]
    fn atlas_contains_each_baked_model_texture() {
        let model = cantera_core::model::fallback("minecraft:oak_slab[type=bottom]");
        let sprites: Sprites = model
            .quads
            .iter()
            .map(|q| {
                (
                    q.texture.clone(),
                    Arc::new(FaceTexture {
                        key: q.texture.to_string(),
                        image: solid(2, [120, 130, 140, 255]),
                    }),
                )
            })
            .collect();
        let atlas = Atlas::build(model_tiles("minecraft:oak_slab", &model, &sprites));
        for key in model_keys("minecraft:oak_slab", &model, &sprites, [0; 3]) {
            assert!(atlas.uv(&key).is_some(), "missing {key}");
        }
    }
}

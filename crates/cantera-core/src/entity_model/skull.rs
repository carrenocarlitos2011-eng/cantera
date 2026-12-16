use super::{cube, dynamic::DynamicTextures, EntityData};
use crate::model::BakedModel;
use glam::{Mat4, Vec3};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

pub(crate) fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("CANTERA_DATA_DIR") {
        return path.into();
    }
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    base.unwrap_or_default().join("cantera")
}

// SHA-1 is used solely to address the existing local skin cache.
fn sha1(input: &[u8]) -> String {
    let mut bytes = input.to_vec();
    let len = (bytes.len() as u64).wrapping_mul(8);
    bytes.push(128);
    while bytes.len() % 64 != 56 {
        bytes.push(0);
    }
    bytes.extend_from_slice(&len.to_be_bytes());
    let mut h = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    for block in bytes.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

pub(crate) fn bake(
    state: &str,
    data: &EntityData,
    dir: &Path,
    dynamic: &DynamicTextures,
) -> BakedModel {
    let id = crate::blockstate::base_id(state)
        .strip_prefix("minecraft:")
        .unwrap_or(crate::blockstate::base_id(state));
    let player = id.starts_with("player_");
    let texture = if id.starts_with("wither_skeleton_") {
        "entity/skeleton/wither_skeleton"
    } else if id.starts_with("skeleton_") {
        "entity/skeleton/skeleton"
    } else if id.starts_with("zombie_") {
        "entity/zombie/zombie"
    } else if id.starts_with("creeper_") {
        "entity/creeper/creeper"
    } else if id.starts_with("dragon_") {
        "entity/enderdragon/dragon"
    } else if id.starts_with("piglin_") {
        "entity/piglin/piglin"
    } else {
        "entity/player/wide/steve"
    };
    let mut tex = std::sync::Arc::<str>::from(texture);
    let mut size = (64, 64);
    if player {
        if let Some(skin) = &data.skin {
            let hash = if skin.len() == 40 && skin.bytes().all(|b| b.is_ascii_hexdigit()) {
                skin.to_ascii_lowercase()
            } else if skin.starts_with("https://") || skin.starts_with("http://") {
                sha1(skin.as_bytes())
            } else {
                String::new()
            };
            if !hash.is_empty() {
                if let Ok(img) = image::open(dir.join("skins").join(format!("{hash}.png"))) {
                    let img = img.to_rgba8();
                    if img.width() == 64 && (img.height() == 64 || img.height() == 32) {
                        size = img.dimensions();
                        let mut h = rustc_hash::FxHasher::default();
                        size.hash(&mut h);
                        img.as_raw().hash(&mut h);
                        tex = dynamic.insert(h.finish(), img);
                    }
                }
            }
        }
    }
    let wall = id.contains("_wall_");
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
    let origin = if wall { [4., 4., 8.] } else { [4., 0., 4.] };
    let mut boxes = vec![cube(origin, [8., 8., 8.], (0, 0), &tex)];
    if player || id.starts_with("zombie_") {
        let mut hat = cube(origin, [8., 8., 8.], (32, 0), &tex);
        hat.0.inflate = 0.25;
        boxes.push(hat);
    }
    if id.starts_with("dragon_") {
        size = (256, 256);
        boxes = vec![
            cube([0., 0., 4.], [16., 16., 16.], (112, 30), &tex),
            cube([2., 0., -8.], [12., 5., 16.], (176, 44), &tex),
            cube([2., -4., -8.], [12., 4., 16.], (176, 65), &tex),
            cube([1., 12., 8.], [2., 4., 6.], (0, 0), &tex),
            cube([13., 12., 8.], [2., 4., 6.], (0, 0), &tex),
        ];
    } else if id.starts_with("piglin_") {
        boxes.push(cube([6., 1., -1.], [4., 4., 1.], (31, 1), &tex));
        boxes.push(cube([0., 1., 5.], [4., 6., 1.], (51, 6), &tex));
        boxes.push(cube([12., 1., 5.], [4., 6., 1.], (39, 6), &tex));
    }
    let quads = boxes
        .iter()
        .flat_map(|(b, t)| b.quads(t, size, transform))
        .collect();
    BakedModel {
        quads,
        boxes: vec![],
        occludes: [false; 6],
        full_cube: false,
        translucent_hint: false,
    }
}

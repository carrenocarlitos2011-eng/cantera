//! Native-size texture atlas with wrapped margins and mipmaps.

use crate::mesh::Texture;
use std::collections::HashMap;

/// Largest atlas side; wgpu's default limit for 2D textures.
pub const MAX_SIDE: u32 = 8192;
/// Side of the flat-color tiles used when a block has no texture.
const FLAT_TILE: u32 = 16;

pub struct Atlas {
    pub side: u32,
    /// Mipmap alignment in pixels (a power of two).
    pub tile: u32,
    /// Level 0.
    pub rgba: Vec<u8>,
    /// Levels 1.. (each half the side of the previous), down to 1 px tiles.
    pub mips: Vec<Vec<u8>>,
    slots: HashMap<String, [f32; 4]>,
}

/// Halves an RGBA image of side `side` with a 2×2 box filter.
fn downsample(rgba: &[u8], side: u32) -> Vec<u8> {
    let half = side / 2;
    let mut out = vec![0u8; (half * half * 4) as usize];
    for y in 0..half {
        for x in 0..half {
            for c in 0..4 {
                let at = |dx: u32, dy: u32| {
                    rgba[(((2 * y + dy) * side + 2 * x + dx) * 4 + c) as usize] as u32
                };
                let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                out[((y * half + x) * 4 + c) as usize] = ((sum + 2) / 4) as u8;
            }
        }
    }
    out
}

/// Largest power of two not above `n` (at least 1).
fn pow2_floor(n: u32) -> u32 {
    1 << (u32::BITS - 1 - n.max(1).leading_zeros())
}

impl Atlas {
    pub fn build(tiles: Vec<(String, Texture)>) -> Atlas {
        Atlas::build_with_max(tiles, MAX_SIDE)
    }

    /// Pack distinct keys at native size; the first texture for a key wins.
    pub fn build_with_max(tiles: Vec<(String, Texture)>, max_side: u32) -> Atlas {
        Self::try_build_with_max(tiles, max_side).unwrap_or_else(|err| panic!("{err}"))
    }

    /// Pack textures, returning an error when the atlas limit is exceeded.
    pub fn try_build_with_max(
        tiles: Vec<(String, Texture)>,
        max_side: u32,
    ) -> Result<Atlas, String> {
        let mut seen = std::collections::HashSet::new();
        let mut tiles: Vec<_> = tiles
            .into_iter()
            .filter(|(k, _)| seen.insert(k.clone()))
            .collect();
        assert!(
            tiles.iter().all(|(_, t)| t.width > 0 && t.height > 0),
            "empty atlas texture"
        );
        let tile = tiles
            .iter()
            .map(|(_, t)| pow2_floor(t.width.min(t.height)))
            .max()
            .unwrap_or(FLAT_TILE)
            .min(FLAT_TILE);
        let margin = (tile / 2).max(1);
        let align = |n: u32| n.div_ceil(tile) * tile;
        tiles.sort_by_key(|(_, t)| std::cmp::Reverse(align(t.height + 2 * margin)));
        let limit = pow2_floor(max_side.min(MAX_SIDE));
        assert!(limit >= 2, "atlas limit must be at least 2");
        let mut side = tile.max(2).min(limit);
        let positions = loop {
            let mut positions = Vec::with_capacity(tiles.len());
            let (mut x, mut y, mut shelf) = (0, 0, 0);
            for (_, tex) in &tiles {
                let w = align(tex.width + 2 * margin);
                let h = align(tex.height + 2 * margin);
                if w > side || h > side {
                    break;
                }
                if x + w > side {
                    x = 0;
                    y += shelf;
                    shelf = 0;
                }
                if y + h > side {
                    break;
                }
                positions.push((x, y, w, h));
                x += w;
                shelf = shelf.max(h);
            }
            if positions.len() == tiles.len() {
                break positions;
            }
            if side >= limit {
                return Err(format!("native textures do not fit in atlas limit {limit}"));
            }
            side = (side * 2).min(limit);
        };
        let mut rgba = vec![0u8; (side * side * 4) as usize];
        let mut slots = HashMap::new();
        for ((key, tex), (ox, oy, w, h)) in tiles.into_iter().zip(positions) {
            for y in 0..h {
                for x in 0..w {
                    let sx = (x + tex.width - margin % tex.width) % tex.width;
                    let sy = (y + tex.height - margin % tex.height) % tex.height;
                    let p = tex
                        .rgba
                        .get((sy * tex.width + sx) as usize)
                        .copied()
                        .unwrap_or([255, 0, 255, 255]);
                    let at = (((oy + y) * side + ox + x) * 4) as usize;
                    rgba[at..at + 4].copy_from_slice(&p);
                }
            }
            let s = side as f32;
            slots.insert(
                key,
                [
                    (ox + margin) as f32 / s,
                    (oy + margin) as f32 / s,
                    (ox + margin + tex.width) as f32 / s,
                    (oy + margin + tex.height) as f32 / s,
                ],
            );
        }
        let mut mips: Vec<Vec<u8>> = Vec::new();
        let mut level_tile = tile;
        let mut level_side = side;
        while level_tile > 1 {
            let next = downsample(mips.last().unwrap_or(&rgba), level_side);
            level_side /= 2;
            level_tile /= 2;
            mips.push(next);
        }
        Ok(Atlas {
            side,
            tile,
            rgba,
            mips,
            slots,
        })
    }

    /// Number of mip levels, level 0 included.
    pub fn levels(&self) -> u32 {
        self.mips.len() as u32 + 1
    }

    /// `u0, v0, u1, v1` of a key's slot (inside the margin).
    pub fn uv(&self, key: &str) -> Option<[f32; 4]> {
        self.slots.get(key).copied()
    }

    /// `u0, v0, width, height` of a key's slot (inside the margin).
    pub fn slot(&self, key: &str) -> Option<[f32; 4]> {
        self.slots
            .get(key)
            .map(|&[u0, v0, u1, v1]| [u0, v0, u1 - u0, v1 - v0])
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_when_textures_do_not_fit() {
        let texture = Texture {
            width: 64,
            height: 64,
            rgba: vec![[1; 4]; 64 * 64],
        };
        let error = match Atlas::try_build_with_max(vec![("large".into(), texture)], 32) {
            Err(error) => error,
            Ok(_) => panic!("expected atlas limit error"),
        };
        assert!(error.contains("native textures do not fit"));
    }
}

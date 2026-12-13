//! The cantera logo as vector data (from `cantera-art/logo.svg`), so it can be
//! drawn at any size and rasterized for the window icon without an image file.

use glam::Vec2;

/// `logo.svg` viewBox: x, y, width, height.
pub const VIEWBOX: [f32; 4] = [298.0, 242.0, 675.0, 739.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The cream "C".
    Body,
    /// The orange blocks.
    Block,
}

pub const POLYGONS: [(Part, &[[f32; 2]]); 8] = [
    (
        Part::Body,
        &[
            [308.0, 418.0],
            [627.0, 242.0],
            [921.0, 410.0],
            [797.0, 481.0],
            [627.0, 386.0],
            [436.0, 491.0],
        ],
    ),
    (
        Part::Body,
        &[
            [298.0, 455.0],
            [604.0, 630.0],
            [604.0, 768.0],
            [426.0, 666.0],
            [426.0, 732.0],
            [626.0, 847.0],
            [626.0, 981.0],
            [298.0, 790.0],
        ],
    ),
    (
        Part::Body,
        &[
            [627.0, 457.0],
            [742.0, 523.0],
            [616.0, 595.0],
            [499.0, 528.0],
        ],
    ),
    (
        Part::Block,
        &[
            [646.0, 624.0],
            [749.0, 565.0],
            [847.0, 623.0],
            [742.0, 682.0],
        ],
    ),
    (
        Part::Block,
        &[
            [756.0, 697.0],
            [856.0, 641.0],
            [856.0, 747.0],
            [756.0, 805.0],
        ],
    ),
    (
        Part::Block,
        &[
            [778.0, 548.0],
            [876.0, 491.0],
            [968.0, 547.0],
            [871.0, 604.0],
        ],
    ),
    (
        Part::Block,
        &[
            [882.0, 622.0],
            [973.0, 570.0],
            [973.0, 678.0],
            [882.0, 731.0],
        ],
    ),
    (
        Part::Block,
        &[
            [662.0, 885.0],
            [794.0, 812.0],
            [794.0, 900.0],
            [662.0, 972.0],
        ],
    ),
];

/// Ear clipping: indices of triangles that exactly cover a simple polygon.
pub fn triangles(poly: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let n = poly.len();
    // Winding sign, so "convex corner" means the same thing either way round.
    let winding: f32 = (0..n)
        .map(|i| cross([0.0, 0.0], poly[i], poly[(i + 1) % n]))
        .sum::<f32>()
        .signum();
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    while left.len() > 3 {
        let m = left.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (left[(i + m - 1) % m], left[i], left[(i + 1) % m]);
            let (pa, pb, pc) = (poly[a], poly[b], poly[c]);
            cross(pa, pb, pc) * winding > 0.0
                && left.iter().all(|&j| {
                    j == a
                        || j == b
                        || j == c
                        || !(cross(pa, pb, poly[j]) * winding >= 0.0
                            && cross(pb, pc, poly[j]) * winding >= 0.0
                            && cross(pc, pa, poly[j]) * winding >= 0.0)
                })
        });
        // A degenerate polygon has no ear; clip anyway rather than loop forever.
        let i = ear.unwrap_or(0);
        out.push([left[(i + m - 1) % m], left[i], left[(i + 1) % m]]);
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

/// Maps viewBox coordinates into the rect at `min` of `size`: uniform scale,
/// centered.
pub fn fit(min: Vec2, size: Vec2) -> impl Fn([f32; 2]) -> Vec2 {
    let [vx, vy, vw, vh] = VIEWBOX;
    let scale = (size.x / vw).min(size.y / vh);
    let offset = min + (size - Vec2::new(vw, vh) * scale) / 2.0;
    move |[x, y]| offset + Vec2::new(x - vx, y - vy) * scale
}

/// `size`×`size` RGBA pixels of the logo on a transparent background,
/// antialiased with 4×4 samples per pixel.
pub fn rasterize(size: u32, body: [u8; 4], block: [u8; 4]) -> Vec<u8> {
    const SUB: u32 = 4;
    let f = fit(Vec2::ZERO, Vec2::splat(size as f32));
    let polys: Vec<(Part, Vec<Vec2>)> = POLYGONS
        .iter()
        .map(|(part, poly)| (*part, poly.iter().map(|&p| f(p)).collect()))
        .collect();
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (mut n_body, mut n_block) = (0u32, 0u32);
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let p = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SUB as f32,
                        y as f32 + (sy as f32 + 0.5) / SUB as f32,
                    );
                    match polys.iter().find(|(_, poly)| inside(poly, p)) {
                        Some((Part::Body, _)) => n_body += 1,
                        Some((Part::Block, _)) => n_block += 1,
                        None => {}
                    }
                }
            }
            let covered = n_body + n_block;
            if covered == 0 {
                continue;
            }
            let color = if n_body >= n_block { body } else { block };
            let alpha = color[3] as u32 * covered / (SUB * SUB);
            let i = ((y * size + x) * 4) as usize;
            out[i..i + 3].copy_from_slice(&color[..3]);
            out[i + 3] = alpha as u8;
        }
    }
    out
}

/// Even-odd point-in-polygon test.
fn inside(poly: &[Vec2], p: Vec2) -> bool {
    let mut odd = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
        j = i;
    }
    odd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(pts: &[[f32; 2]]) -> f32 {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    #[test]
    fn triangulation_preserves_area() {
        for (_, poly) in POLYGONS {
            let tris = triangles(poly);
            assert_eq!(tris.len(), poly.len() - 2);
            let sum: f32 = tris
                .iter()
                .map(|t| area(&[poly[t[0]], poly[t[1]], poly[t[2]]]))
                .sum();
            let want = area(poly);
            assert!((sum - want).abs() <= want * 0.005, "{sum} vs {want}");
        }
    }

    #[test]
    fn fit_keeps_logo_inside_rect() {
        let f = fit(Vec2::new(10.0, 20.0), Vec2::new(100.0, 50.0));
        for (_, poly) in POLYGONS {
            for &p in poly {
                let v = f(p);
                assert!(
                    (10.0..=110.0).contains(&v.x) && (20.0..=70.0).contains(&v.y),
                    "{v}"
                );
            }
        }
    }

    #[test]
    fn raster_has_both_colors_and_transparent_corner() {
        let body = [0xea, 0xe5, 0xdc, 255];
        let block = [0xd9, 0x77, 0x42, 255];
        let px = rasterize(64, body, block);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(px[3], 0);
        let has = |c: [u8; 4]| px.chunks(4).any(|p| p == c);
        assert!(has(body));
        assert!(has(block));
    }
}

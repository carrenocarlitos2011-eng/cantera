//! A software rasterizer over the same quads the GPU draws: slower, but it
//! needs no graphics adapter at all and gives the same picture.

use crate::mesh::{FreeQuad, TextureQuad, AO_CURVE, SHADE};
use crate::view::Camera;
use crate::Options;
use glam::{Vec3, Vec4};
use rayon::prelude::*;

/// An RGBA picture, row 0 at the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            rgba.extend_from_slice(&fill);
        }
        Image {
            width,
            height,
            rgba,
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 4].try_into().unwrap()
    }

    pub fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = ((y as u32 * self.width + x as u32) * 4) as usize;
        over(&mut self.rgba[i..i + 4], c);
    }

    /// Averages `factor` x `factor` blocks of pixels into one.
    pub fn downsample(&self, factor: u32) -> Image {
        if factor <= 1 {
            return self.clone();
        }
        self.resolve(factor, false)
    }

    pub(crate) fn into_straight_alpha(mut self, factor: u32) -> Image {
        if factor > 1 {
            return self.resolve(factor, true);
        }
        for pixel in self.rgba.as_chunks_mut::<4>().0 {
            let alpha = u64::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = straight_channel(u64::from(*channel) * 255, alpha);
            }
        }
        self
    }

    fn resolve(&self, factor: u32, premultiplied: bool) -> Image {
        let (w, h) = (self.width / factor, self.height / factor);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        let samples = u64::from(factor).pow(2);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u64; 4];
                for j in 0..factor {
                    for i in 0..factor {
                        let p = self.pixel(x * factor + i, y * factor + j);
                        let weight = if premultiplied { 255 } else { u64::from(p[3]) };
                        for k in 0..3 {
                            sum[k] += u64::from(p[k]) * weight;
                        }
                        sum[3] += u64::from(p[3]);
                    }
                }
                let alpha = (sum[3] + samples / 2) / samples;
                if alpha == 0 {
                    out.extend([0; 4]);
                } else {
                    out.extend([
                        straight_channel(sum[0], sum[3]),
                        straight_channel(sum[1], sum[3]),
                        straight_channel(sum[2], sum[3]),
                        alpha as u8,
                    ]);
                }
            }
        }
        Image {
            width: w,
            height: h,
            rgba: out,
        }
    }

    /// PNG bytes.
    pub fn to_png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&self.rgba)?;
        }
        Ok(out)
    }
}

fn straight_channel(weighted: u64, alpha: u64) -> u8 {
    (weighted + alpha / 2)
        .checked_div(alpha)
        .unwrap_or(0)
        .min(255) as u8
}

/// Source-over on straight RGBA, including drawing onto a transparent image.
pub(crate) fn over(dst: &mut [u8], src: [u8; 4]) {
    let alpha = u64::from(src[3]);
    if alpha == 0 {
        return;
    }
    let src_weight = alpha * 255;
    let dst_weight = u64::from(dst[3]) * (255 - alpha);
    let total = src_weight + dst_weight;
    for k in 0..3 {
        dst[k] = straight_channel(
            u64::from(src[k]) * src_weight + u64::from(dst[k]) * dst_weight,
            total,
        );
    }
    dst[3] = ((total + 127) / 255) as u8;
}

pub(crate) fn light_rgb(rgb: &mut [u8], light: [f32; 3], clay: f32) {
    for ((channel, material), factor) in rgb.iter_mut().zip([0.910, 0.886, 0.843]).zip(light) {
        let value = f32::from(*channel) * (1.0 - clay) + 255.0 * material * clay;
        *channel = (value * factor).round() as u8;
    }
}

/// A triangle in pixel coordinates with depth.
#[derive(Clone, Copy)]
struct Tri<'a> {
    p: [[f32; 3]; 3],
    rgba: [u8; 4],
    uv: [[f32; 2]; 3],
    inv_w: [f32; 3],
    ao: [f32; 3],
    texture: Option<&'a TextureQuad>,
    lighting: Option<([f32; 3], f32, f32)>,
    y_min: f32,
    y_max: f32,
}

fn shaded(q: &FreeQuad) -> [u8; 4] {
    let s = SHADE[q.face()];
    [
        (f32::from(q.rgba[0]) * s).round() as u8,
        (f32::from(q.rgba[1]) * s).round() as u8,
        (f32::from(q.rgba[2]) * s).round() as u8,
        q.rgba[3],
    ]
}

fn facing_camera(q: &FreeQuad, cam: &Camera) -> bool {
    let n = Vec3::from_array(q.normal);
    if cam.ortho {
        n.dot(cam.forward) < 0.0
    } else {
        let c = q.corners()[0];
        n.dot(cam.eye - Vec3::from_array(c)) > 0.0
    }
}

/// Clip-space polygon cut against the near plane (z >= 0 in the 0..1 depth
/// convention); for a perspective camera that also drops what is behind it.
fn clip_near(poly: &[(Vec4, [f32; 2], f32)]) -> Vec<(Vec4, [f32; 2], f32)> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ain, bin) = (a.0.z >= 0.0, b.0.z >= 0.0);
        if ain {
            out.push(a);
        }
        if ain != bin {
            let t = a.0.z / (a.0.z - b.0.z);
            out.push((
                a.0 + (b.0 - a.0) * t,
                [
                    a.1[0] + (b.1[0] - a.1[0]) * t,
                    a.1[1] + (b.1[1] - a.1[1]) * t,
                ],
                a.2 + (b.2 - a.2) * t,
            ));
        }
    }
    out
}

fn triangles<'a>(
    quads: &[(&FreeQuad, Option<&'a TextureQuad>)],
    cam: &Camera,
    scale: f32,
    opts: &Options,
) -> Vec<Tri<'a>> {
    let (w, h) = (cam.width as f32 * scale, cam.height as f32 * scale);
    let lighting = opts.lighting.map(|l| (l.faces(), l.clay_mix));
    quads
        .par_iter()
        .flat_map_iter(|(q, texture)| {
            let mut out = Vec::new();
            if !facing_camera(q, cam) {
                return out.into_iter();
            }
            let clip: Vec<_> = q
                .corners()
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    (
                        cam.view_proj * Vec4::new(c[0], c[1], c[2], 1.0),
                        texture.map_or([0.0; 2], |t| t.uv[i]),
                        AO_CURVE[q.ao[i] as usize],
                    )
                })
                .collect();
            let poly = clip_near(&clip);
            if poly.len() < 3 {
                return out.into_iter();
            }
            let pts: Vec<_> = poly
                .iter()
                .map(|(c, uv, ao)| {
                    let n = c.truncate() / c.w;
                    (
                        [(n.x * 0.5 + 0.5) * w, (1.0 - (n.y * 0.5 + 0.5)) * h, n.z],
                        *uv,
                        1.0 / c.w,
                        *ao,
                    )
                })
                .collect();
            let mut tinted = **q;
            tinted.rgba = texture.map_or(q.rgba, |t| t.tint);
            let face_light = lighting.map(|(faces, clay)| {
                let face = q.face();
                (
                    faces[face].map(|factor| factor * SHADE[face]),
                    clay,
                    f32::from(q.emission.min(15)) / 15.0,
                )
            });
            let rgba = if face_light.is_some() {
                tinted.rgba
            } else {
                shaded(&tinted)
            };
            let flip_diag = pts.len() == 4 && q.ao[0] + q.ao[2] < q.ao[1] + q.ao[3];
            if flip_diag {
                for tri in [[0usize, 1, 3], [1, 2, 3]] {
                    let vertices = tri.map(|k| pts[k]);
                    let p = vertices.map(|v| v.0);
                    let ys = [p[0][1], p[1][1], p[2][1]];
                    out.push(Tri {
                        p,
                        rgba,
                        uv: vertices.map(|v| v.1),
                        inv_w: vertices.map(|v| v.2),
                        ao: vertices.map(|v| v.3),
                        texture: *texture,
                        lighting: face_light,
                        y_min: ys.iter().copied().fold(f32::MAX, f32::min),
                        y_max: ys.iter().copied().fold(f32::MIN, f32::max),
                    });
                }
            } else {
                for i in 1..pts.len() - 1 {
                    let vertices = [pts[0], pts[i], pts[i + 1]];
                    let p = vertices.map(|v| v.0);
                    let ys = [p[0][1], p[1][1], p[2][1]];
                    out.push(Tri {
                        p,
                        rgba,
                        uv: vertices.map(|v| v.1),
                        inv_w: vertices.map(|v| v.2),
                        ao: vertices.map(|v| v.3),
                        texture: *texture,
                        lighting: face_light,
                        y_min: ys.iter().copied().fold(f32::MAX, f32::min),
                        y_max: ys.iter().copied().fold(f32::MIN, f32::max),
                    });
                }
            }
            out.into_iter()
        })
        .collect()
}

/// Draws one triangle into a band of rows `[y0, y1)`.
fn draw(
    t: &Tri<'_>,
    width: usize,
    y0: usize,
    y1: usize,
    color: &mut [u8],
    depth: &mut [f32],
    blend: bool,
) {
    let [a, b, c] = t.p;
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() < 1e-9 {
        return;
    }
    let min_x = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
    let max_x = (a[0].max(b[0]).max(c[0]).ceil().max(0.0) as usize).min(width.saturating_sub(1));
    let min_y = (t.y_min.floor().max(y0 as f32)) as usize;
    let max_y = (t.y_max.ceil().min(y1 as f32 - 1.0).max(0.0)) as usize;
    if min_y > max_y || min_x > max_x {
        return;
    }
    let inv = 1.0 / area;
    let eps = -1e-4;
    for y in min_y..=max_y.min(y1.saturating_sub(1)) {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) * inv;
            let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) * inv;
            let w2 = 1.0 - w0 - w1;
            if w0 < eps || w1 < eps || w2 < eps {
                continue;
            }
            if blend {
                let top_left = |p: [f32; 3], q: [f32; 3]| {
                    let (p, q) = if area > 0.0 { (p, q) } else { (q, p) };
                    q[1] < p[1] || (q[1] == p[1] && q[0] > p[0])
                };
                if (w0.abs() < 1e-6 && !top_left(b, c))
                    || (w1.abs() < 1e-6 && !top_left(c, a))
                    || (w2.abs() < 1e-6 && !top_left(a, b))
                {
                    continue;
                }
            }
            let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
            if !(0.0..=1.0).contains(&z) {
                continue;
            }
            let i = (y - y0) * width + x;
            if z > depth[i] {
                continue;
            }
            let mut rgba = t.rgba;
            let ao = w0 * t.ao[0] + w1 * t.ao[1] + w2 * t.ao[2];
            if t.lighting.is_none() && ao < 1.0 {
                for ch in &mut rgba[..3] {
                    *ch = (f32::from(*ch) * ao).round() as u8;
                }
            }
            if let Some(texture) = t.texture {
                let weights = [w0 * t.inv_w[0], w1 * t.inv_w[1], w2 * t.inv_w[2]];
                let sum = weights.iter().sum::<f32>();
                let uv = std::array::from_fn::<_, 2, _>(|c| {
                    (0..3).map(|j| weights[j] * t.uv[j][c]).sum::<f32>() / sum
                });
                let side = texture.atlas.side;
                let uv = if let Some(rect) = texture.repeat_rect {
                    std::array::from_fn(|i| {
                        let half = 0.5 / side as f32;
                        (rect[i] + uv[i].rem_euclid(1.0) * (rect[i + 2] - rect[i]))
                            .clamp(rect[i] + half, rect[i + 2] - half)
                    })
                } else {
                    uv
                };
                let x = ((uv[0] * side as f32) as u32).min(side - 1);
                let y = ((uv[1] * side as f32) as u32).min(side - 1);
                let offset = ((y * side + x) * 4) as usize;
                let pixel = &texture.atlas.rgba[offset..offset + 4];
                if (!blend && pixel[3] < 128) || (blend && pixel[3] == 0) {
                    continue;
                }
                for k in 0..4 {
                    rgba[k] = ((u16::from(rgba[k]) * u16::from(pixel[k]) + 127) / 255) as u8;
                }
            }
            let o = i * 4;
            if let Some((light, clay, emission)) = t.lighting {
                light_rgb(
                    &mut rgba[..3],
                    light.map(|factor| factor * ao * (1.0 - emission) + emission),
                    clay,
                );
            }
            if blend {
                over(&mut color[o..o + 4], rgba);
            } else {
                depth[i] = z;
                color[o..o + 3].copy_from_slice(&rgba[..3]);
                color[o + 3] = 255;
            }
        }
    }
}

/// Renders `quads` from `cam` into a `cam.width` x `cam.height` picture,
/// drawing at `ssaa` times the size and averaging down for smooth edges.
pub fn render_cpu(
    quads: &[&FreeQuad],
    textures: &[Option<&TextureQuad>],
    cam: &Camera,
    opts: &Options,
) -> Image {
    let ssaa = opts.ssaa.clamp(1, 4);
    let scale = ssaa as f32;
    let (w, h) = ((cam.width * ssaa) as usize, (cam.height * ssaa) as usize);
    let (opaque, clear): (Vec<_>, Vec<_>) = quads
        .iter()
        .copied()
        .zip(textures.iter().copied())
        .partition(|(q, _)| !q.is_clear());
    let opaque_tris = triangles(&opaque, cam, scale, opts);
    // Far to near, so each see-through face tints what is behind it.
    let mut clear_sorted = clear;
    let depth_of = |(q, _): &(&FreeQuad, Option<&TextureQuad>)| {
        let c = q
            .corners()
            .iter()
            .map(|p| Vec3::from_array(*p))
            .sum::<Vec3>()
            / 4.0;
        (c - cam.eye).dot(cam.forward)
    };
    clear_sorted.sort_by(|a, b| depth_of(b).total_cmp(&depth_of(a)));
    let clear_tris = triangles(&clear_sorted, cam, scale, opts);
    let rows = (h / (rayon::current_num_threads() * 4)).max(8);
    let mut color = vec![0u8; w * h * 4];
    let background = if opts.background[3] == 0 {
        [0; 4]
    } else {
        opts.background
    };
    color.as_chunks_mut::<4>().0.fill(background);
    color
        .par_chunks_mut(w * 4 * rows)
        .enumerate()
        .for_each(|(band, chunk)| {
            let y0 = band * rows;
            let n = chunk.len() / (w * 4);
            let y1 = y0 + n;
            let mut depth = vec![f32::MAX; w * n];
            for t in opaque_tris
                .iter()
                .filter(|t| t.y_max >= y0 as f32 && t.y_min <= y1 as f32)
            {
                draw(t, w, y0, y1, chunk, &mut depth, false);
            }
            for t in clear_tris
                .iter()
                .filter(|t| t.y_max >= y0 as f32 && t.y_min <= y1 as f32)
            {
                draw(t, w, y0, y1, chunk, &mut depth, true);
            }
        });
    let mut big = Image {
        width: w as u32,
        height: h as u32,
        rgba: color,
    };
    if ssaa > 1 {
        big = big.downsample(ssaa);
    }
    big
}

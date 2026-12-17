//! Cached 20x40 banner previews for the custom banner editor.
//!
//! Textures are only recomputed when the banner's base color or layers change,
//! so normal UI frames only draw cached `egui::TextureHandle`s.

use cantera_core::catalog;
use cantera_core::entity_model::sign::dye_color;
use cantera_world::BANNER_PATTERNS;
use eframe::egui;

const W: usize = 20;
const H: usize = 40;

#[derive(Default)]
pub struct BannerPreviewCache {
    live_key: Option<(String, Vec<(String, String)>)>,
    live_tex: Option<egui::TextureHandle>,
    pattern_thumbs: Option<Vec<(&'static str, egui::TextureHandle)>>,
    has_jar: Option<bool>,
}

impl BannerPreviewCache {
    fn sync_catalog(&mut self) -> bool {
        let has_jar = catalog::active().baked().is_some();
        if self.has_jar != Some(has_jar) {
            self.has_jar = Some(has_jar);
            self.live_key = None;
            self.pattern_thumbs = None;
        }
        has_jar
    }

    /// Returns the cached live preview texture, updating it only when inputs change.
    pub fn live_texture(
        &mut self,
        ctx: &egui::Context,
        base_color: &str,
        patterns: &[(String, String)],
    ) -> &egui::TextureHandle {
        self.sync_catalog();
        let dirty = self
            .live_key
            .as_ref()
            .is_none_or(|(c, p)| c != base_color || p.as_slice() != patterns);
        if dirty {
            let pairs: Vec<(&str, &str)> = patterns
                .iter()
                .map(|(p, c)| (p.as_str(), c.as_str()))
                .collect();
            let rgba = render_banner_rgba(base_color, &pairs);
            let image = egui::ColorImage::from_rgba_unmultiplied([W, H], &rgba);
            match &mut self.live_tex {
                Some(tex) => tex.set(image, egui::TextureOptions::NEAREST),
                None => {
                    self.live_tex = Some(ctx.load_texture(
                        "banner_live_preview",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
            }
            self.live_key = Some((base_color.to_owned(), patterns.to_vec()));
        }
        self.live_tex.as_ref().expect("live texture initialized")
    }

    /// Returns cached 20x40 thumbnails for all 40 banner patterns, generated once.
    pub fn pattern_thumbnails(
        &mut self,
        ctx: &egui::Context,
    ) -> &[(&'static str, egui::TextureHandle)] {
        self.sync_catalog();
        self.pattern_thumbs.get_or_insert_with(|| {
            BANNER_PATTERNS
                .iter()
                .map(|&(name, _)| {
                    let rgba = render_banner_rgba("gray", &[(name, "white")]);
                    let image = egui::ColorImage::from_rgba_unmultiplied([W, H], &rgba);
                    let tex = ctx.load_texture(
                        format!("banner_pat_{name}"),
                        image,
                        egui::TextureOptions::NEAREST,
                    );
                    (name, tex)
                })
                .collect()
        })
    }
}

pub fn dye_color32(dye: &str) -> egui::Color32 {
    let rgb = dye_color(dye);
    egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn render_banner_rgba(base_color: &str, patterns: &[(&str, &str)]) -> Vec<u8> {
    if let Some(rgba) = catalog::active()
        .baked()
        .and_then(|cache| cache.banner_preview_rgba(base_color, patterns))
    {
        return rgba;
    }
    fallback_rgba(base_color, patterns)
}

fn fallback_rgba(base_color: &str, patterns: &[(&str, &str)]) -> Vec<u8> {
    let base = dye_rgb(base_color);
    let mut out = vec![0u8; W * H * 4];
    for px in out.as_chunks_mut::<4>().0 {
        px[0] = base[0];
        px[1] = base[1];
        px[2] = base[2];
        px[3] = 255;
    }
    for &(pattern, color) in patterns.iter().take(16) {
        let name = pattern.strip_prefix("minecraft:").unwrap_or(pattern);
        let rgb = dye_rgb(color);
        for y in 0..H {
            for x in 0..W {
                let a = pattern_alpha(name, x as i32, y as i32);
                if a == 0 {
                    continue;
                }
                let dst = &mut out[(y * W + x) * 4..][..4];
                if a == 255 {
                    dst[0] = rgb[0];
                    dst[1] = rgb[1];
                    dst[2] = rgb[2];
                } else {
                    let a = u16::from(a);
                    for i in 0..3 {
                        dst[i] = ((u16::from(rgb[i]) * a + u16::from(dst[i]) * (255 - a) + 127)
                            / 255) as u8;
                    }
                }
            }
        }
    }
    out
}

fn dye_rgb(dye: &str) -> [u8; 3] {
    let rgb = dye_color(dye);
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
}

/// Procedural 20x40 masks used only when no Minecraft resource jar is loaded.
fn pattern_alpha(name: &str, x: i32, y: i32) -> u8 {
    let on = match name {
        "base" => true,
        "square_bottom_left" => x < 7 && y >= 33,
        "square_bottom_right" => x >= 13 && y >= 33,
        "square_top_left" => x < 7 && y < 7,
        "square_top_right" => x >= 13 && y < 7,
        "stripe_bottom" => y >= 30,
        "stripe_top" => y < 10,
        "stripe_left" => x < 5,
        "stripe_right" => x >= 15,
        "stripe_center" => (7..13).contains(&x),
        "stripe_middle" => (17..23).contains(&y),
        "stripe_downright" => (y - 2 * x).abs() <= 3,
        "stripe_downleft" => ((39 - y) - 2 * x).abs() <= 3,
        "small_stripes" => x % 4 < 2,
        "cross" => (y - 2 * x).abs() <= 3 || ((39 - y) - 2 * x).abs() <= 3,
        "straight_cross" => (8..12).contains(&x) || (18..22).contains(&y),
        "triangle_bottom" => y >= 30 && (x - 9).abs() <= (39 - y) * 10 / 10,
        "triangle_top" => y < 10 && (x - 9).abs() <= y,
        "triangles_bottom" => y >= 34 && ((x % 5 - 2).abs() <= (39 - y)),
        "triangles_top" => y < 6 && ((x % 5 - 2).abs() <= y),
        "diagonal_left" => y < (20 - x) * 2,
        "diagonal_up_right" => y >= x * 2,
        "diagonal_up_left" => y >= (19 - x) * 2,
        "diagonal_right" => y < x * 2,
        "circle" => (x - 10) * (x - 10) * 4 + (y - 20) * (y - 20) <= 36,
        "rhombus" => (x - 10).abs() * 2 + (y - 20).abs() <= 14,
        "half_vertical" => x < 10,
        "half_horizontal" => y < 20,
        "half_vertical_right" => x >= 10,
        "half_horizontal_bottom" => y >= 20,
        "border" => !(2..18).contains(&x) || !(2..38).contains(&y),
        "curly_border" => {
            !(2..18).contains(&x) || !(2..38).contains(&y) || ((x == 2 || x == 17) && y % 4 < 2)
        }
        "gradient" => return (255u32 * (39 - y as u32) / 39) as u8,
        "gradient_up" => return (255u32 * (y as u32) / 39) as u8,
        "bricks" => y % 6 == 0 || (x + (y / 6) * 4) % 8 == 0,
        "globe" => {
            let r2 = (x - 10) * (x - 10) * 4 + (y - 20) * (y - 20);
            r2 <= 49 && (y % 5 == 0 || (x - 10).abs() <= 1)
        }
        "creeper" => {
            ((4..8).contains(&x) && (12..16).contains(&y))
                || ((12..16).contains(&x) && (12..16).contains(&y))
                || ((8..12).contains(&x) && (16..24).contains(&y))
                || ((6..14).contains(&x) && (20..26).contains(&y))
                || (((6..8).contains(&x) || (12..14).contains(&x)) && (26..28).contains(&y))
        }
        "skull" => {
            ((5..15).contains(&x) && (12..22).contains(&y))
                && !(((6..9).contains(&x) || (11..14).contains(&x)) && (15..18).contains(&y))
                || ((7..13).contains(&x) && (22..26).contains(&y) && x % 2 == 1)
        }
        "flower" => {
            let dx = (x - 10).abs();
            let dy = (y - 20).abs();
            (dx <= 2 && dy <= 2) || (dx + dy <= 8 && (dx == 0 || dy == 0 || dx == dy))
        }
        "mojang" => (x - 10) * (x - 10) * 2 + (y - 20) * (y - 20) <= 36 && !(x == 10 && y == 20),
        _ => false,
    };
    if on {
        255
    } else {
        0
    }
}

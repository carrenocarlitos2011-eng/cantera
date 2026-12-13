//! Small stateless widgets and painters shared by the app's panels.

use crate::logo::{self, Part};
use crate::theme::{Palette, ICONS, SEMIBOLD};
use eframe::egui::{self, Color32, FontFamily, Rect, Response, RichText, Ui};

/// Vertical two-color gradient covering `rect`: one quad, colors per vertex.
pub fn gradient_mesh(rect: Rect, top: Color32, bottom: Color32) -> egui::Mesh {
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    m
}

/// Triangles of every logo polygon, computed once.
static LOGO_TRIANGLES: std::sync::LazyLock<Vec<Vec<[usize; 3]>>> = std::sync::LazyLock::new(|| {
    logo::POLYGONS
        .iter()
        .map(|(_, p)| logo::triangles(p))
        .collect()
});

/// The logo's polygons fitted into `rect`.
pub fn logo_mesh(rect: Rect, body: Color32, block: Color32) -> egui::Mesh {
    let f = logo::fit(
        glam::Vec2::new(rect.min.x, rect.min.y),
        glam::Vec2::new(rect.width(), rect.height()),
    );
    let mut m = egui::Mesh::default();
    for ((part, poly), tris) in logo::POLYGONS.iter().zip(LOGO_TRIANGLES.iter()) {
        let color = match part {
            Part::Body => body,
            Part::Block => block,
        };
        let base = m.vertices.len() as u32;
        for &p in *poly {
            let v = f(p);
            m.colored_vertex(egui::pos2(v.x, v.y), color);
        }
        for t in tris {
            m.add_triangle(base + t[0] as u32, base + t[1] as u32, base + t[2] as u32);
        }
    }
    m
}

pub fn paint_logo(painter: &egui::Painter, rect: Rect, body: Color32, block: Color32) {
    painter.add(logo_mesh(rect, body, block));
}

/// Collapsible panel section with a semibold title.
pub fn section<R>(
    ui: &mut Ui,
    id: &str,
    title: &str,
    default_open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) {
    egui::CollapsingHeader::new(RichText::new(title).family(FontFamily::Name(SEMIBOLD.into())))
        .id_salt(id)
        .default_open(default_open)
        .show(ui, body);
}

/// A rounded card that floats over the viewport (tool rail, option pill,
/// banners). `pivot` says which corner of the card sits at `pos`; the card
/// never leaves `bounds`.
pub fn floating<R>(
    ctx: &egui::Context,
    id: &str,
    pos: egui::Pos2,
    pivot: egui::Align2,
    bounds: Rect,
    pal: &Palette,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let id = egui::Id::unique(id);
    // Place by last frame's size; a card wider than `bounds` starts at their
    // left edge (egui's own constrain would centre the overflow).
    let size = ctx
        .memory(|m| m.area_rect(id))
        .map_or(egui::Vec2::ZERO, |r| r.size());
    let want = pivot.anchor_size(pos, size).min;
    let left_top = egui::pos2(
        want.x.min(bounds.right() - size.x).max(bounds.left()),
        want.y.min(bounds.bottom() - size.y).max(bounds.top()),
    );
    egui::Area::new(id)
        // Middle, like windows: a window opened later stacks above the card.
        .order(egui::Order::Middle)
        .fixed_pos(left_top)
        .constrain(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.panel)
                .stroke((1.0, pal.border))
                .corner_radius(8)
                .inner_margin(6)
                .shadow(egui::Shadow {
                    offset: [0, 2],
                    blur: 8,
                    spread: 0,
                    color: Color32::from_black_alpha(60),
                })
                .show(ui, body)
                .inner
        })
}

/// An icon glyph in the icon font family, so Inter's own private-use
/// glyphs never stand in for it.
pub fn icon(glyph: &str) -> RichText {
    RichText::new(glyph).family(FontFamily::Name(ICONS.into()))
}

/// The one orange call to action on a screen.
pub fn primary_button(ui: &mut Ui, pal: &Palette, glyph: Option<&str>, label: &str) -> Response {
    let text = RichText::new(label).color(pal.accent_text).strong();
    let button = match glyph {
        Some(g) => egui::Button::new((icon(g).color(pal.accent_text), text)),
        None => egui::Button::new(text),
    };
    ui.add(button.fill(pal.accent))
}

/// Square 32 px icon button; orange when `selected`.
pub fn icon_button(
    ui: &mut Ui,
    pal: &Palette,
    glyph: &str,
    selected: bool,
    tooltip: &str,
) -> Response {
    let mut text = self::icon(glyph).size(18.0);
    if selected {
        text = text.color(pal.accent_text);
    }
    let mut button = egui::Button::new(text).min_size(egui::vec2(32.0, 32.0));
    if selected {
        button = button.fill(pal.accent);
    }
    ui.add(button).on_hover_text(tooltip)
}

/// Small rounded label.
pub fn chip(
    ui: &mut Ui,
    glyph: Option<&str>,
    text: &str,
    fill: Color32,
    text_color: Color32,
) -> Response {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(g) = glyph {
                ui.label(icon(g).small().color(text_color));
            }
            ui.label(RichText::new(text).small().color(text_color));
        })
        .response
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Pos2};

    #[test]
    fn floating_cards_stay_below_windows() {
        // Windows live in Order::Middle; a card in Foreground would cover them.
        let ctx = egui::Context::default();
        let pal = crate::theme::ThemeMode::Dark.palette();
        let mut order = None;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let r = floating(
                ui.ctx(),
                "card",
                Pos2::ZERO,
                egui::Align2::LEFT_TOP,
                Rect::EVERYTHING,
                &pal,
                |_| {},
            );
            order = Some(r.response.layer_id.order);
        });
        out.textures_delta.clear();
        assert_eq!(order, Some(egui::Order::Middle));
    }

    #[test]
    fn floating_card_stays_inside_bounds() {
        // A card wider than its bounds starts at their left edge instead of
        // spilling over whatever sits left of them (the tool rail).
        let ctx = egui::Context::default();
        let pal = crate::theme::ThemeMode::Dark.palette();
        let bounds = Rect::from_min_max(pos2(100.0, 0.0), pos2(300.0, 400.0));
        let mut rect = Rect::NOTHING;
        for _ in 0..3 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let r = floating(
                    ui.ctx(),
                    "wide",
                    bounds.center_top(),
                    egui::Align2::CENTER_TOP,
                    bounds,
                    &pal,
                    |ui| {
                        ui.allocate_exact_size(egui::vec2(400.0, 20.0), egui::Sense::hover());
                    },
                );
                rect = r.response.rect;
            });
            out.textures_delta.clear();
        }
        assert!(rect.left() >= bounds.left(), "{rect:?}");
    }

    #[test]
    fn gradient_is_one_quad() {
        let (top, bottom) = (Color32::RED, Color32::BLUE);
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0));
        let m = gradient_mesh(rect, top, bottom);
        assert_eq!(m.vertices.len(), 4);
        assert_eq!(m.indices.len(), 6);
        for v in &m.vertices {
            let want = if v.pos.y == rect.top() { top } else { bottom };
            assert_eq!(v.color, want, "{:?}", v.pos);
        }
    }

    #[test]
    fn logo_mesh_stays_in_rect() {
        let (body, block) = (Color32::WHITE, Color32::RED);
        let rect = Rect::from_min_max(pos2(10.0, 20.0), pos2(74.0, 60.0));
        let m = logo_mesh(rect, body, block);
        let inside = |p: Pos2| rect.expand(0.01).contains(p);
        assert!(m.vertices.iter().all(|v| inside(v.pos)));
        assert!(m
            .vertices
            .iter()
            .all(|v| v.color == body || v.color == block));
        assert!(m.vertices.iter().any(|v| v.color == body));
        assert!(m.vertices.iter().any(|v| v.color == block));
        assert!(!m.indices.is_empty());
    }
}

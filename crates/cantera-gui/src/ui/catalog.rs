//! Unified 3D block catalog with families, favorites, recents and live state editor.

use crate::app::{short_id, CanteraApp};
use crate::i18n::Strings;
use crate::state::BlockEditor;
use crate::thumbs::Thumbs;
use crate::ui::dialogs::adaptive_columns;
use crate::ui_kit;
use cantera_core::catalog::{BlockCatalog, CatalogBlock, Family};
use eframe::egui::{self, Color32, Rect, Sense};
use std::sync::Arc;

pub const MAX_RECENT_BLOCKS: usize = 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BlockFamily {
    #[default]
    All,
    Stone,
    Wood,
    Copper,
    BrickTerracotta,
    Colored,
    Glass,
    Light,
    Nature,
    RedstoneUtility,
    SlabsStairs,
    Other,
}

impl BlockFamily {
    pub const ALL: [BlockFamily; 12] = [
        BlockFamily::All,
        BlockFamily::Stone,
        BlockFamily::Wood,
        BlockFamily::Copper,
        BlockFamily::BrickTerracotta,
        BlockFamily::Colored,
        BlockFamily::Glass,
        BlockFamily::Light,
        BlockFamily::Nature,
        BlockFamily::RedstoneUtility,
        BlockFamily::SlabsStairs,
        BlockFamily::Other,
    ];

    pub fn label(self, s: &Strings) -> &'static str {
        match self {
            BlockFamily::All => s.family_all,
            BlockFamily::Stone => s.fam_stone,
            BlockFamily::Wood => s.fam_wood,
            BlockFamily::Copper => s.fam_copper,
            BlockFamily::BrickTerracotta => s.fam_brick_terracotta,
            BlockFamily::Colored => s.fam_colored,
            BlockFamily::Glass => s.fam_glass,
            BlockFamily::Light => s.fam_light,
            BlockFamily::Nature => s.fam_nature,
            BlockFamily::RedstoneUtility => s.fam_redstone_utility,
            BlockFamily::SlabsStairs => s.fam_slabs_stairs,
            BlockFamily::Other => s.fam_other,
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as icon;
        match self {
            BlockFamily::All => icon::SQUARES_FOUR,
            BlockFamily::Stone => icon::CUBE,
            BlockFamily::Wood => icon::TREE,
            BlockFamily::Copper => icon::HEXAGON,
            BlockFamily::BrickTerracotta => icon::WALL,
            BlockFamily::Colored => icon::PALETTE,
            BlockFamily::Glass => icon::SQUARE,
            BlockFamily::Light => icon::LIGHTBULB,
            BlockFamily::Nature => icon::LEAF,
            BlockFamily::RedstoneUtility => icon::LIGHTNING,
            BlockFamily::SlabsStairs => icon::STAIRS,
            BlockFamily::Other => icon::DOTS_THREE,
        }
    }

    pub fn classify(block: &CatalogBlock) -> BlockFamily {
        let id = block.info.id.as_str();
        if id.contains("copper") {
            BlockFamily::Copper
        } else if id.ends_with("_slab") || id.ends_with("_stairs") {
            BlockFamily::SlabsStairs
        } else if id.contains("glass") {
            BlockFamily::Glass
        } else if id.contains("lantern")
            || id.contains("torch")
            || id.contains("glowstone")
            || id.contains("shroomlight")
            || id.contains("froglight")
            || id.contains("lamp")
            || id.contains("beacon")
        {
            BlockFamily::Light
        } else if id.contains("brick") || id.contains("terracotta") {
            BlockFamily::BrickTerracotta
        } else {
            match cantera_core::catalog::family(id) {
                Family::Stone => BlockFamily::Stone,
                Family::Wood => BlockFamily::Wood,
                Family::Plants => BlockFamily::Nature,
                Family::Redstone => BlockFamily::RedstoneUtility,
                Family::Colored => BlockFamily::Colored,
                Family::Decoration | Family::Entities | Family::Fluids | Family::Other => {
                    BlockFamily::Other
                }
            }
        }
    }

    pub fn matches(self, block: &CatalogBlock) -> bool {
        self == BlockFamily::All || Self::classify(block) == self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogTarget {
    ActiveBrush,
    ReplaceMaterial { from: String },
    FieldBinding(String),
}

pub struct CatalogSearch {
    pub catalog: Arc<BlockCatalog>,
    pub query: String,
    pub family: BlockFamily,
    pub ids: Vec<String>,
}

#[derive(Default)]
pub struct CatalogState {
    pub target: Option<CatalogTarget>,
    pub query: String,
    pub family: BlockFamily,
    pub editor: Option<BlockEditor>,
    pub search: Option<CatalogSearch>,
    pub just_opened: bool,
    pub pending_field_result: Option<(String, String)>,
}

impl CatalogState {
    pub fn open(&mut self, target: CatalogTarget, initial_block: Option<&str>) {
        self.target = Some(target);
        self.query.clear();
        self.family = BlockFamily::All;
        self.search = None;
        self.just_opened = true;
        let catalog = cantera_core::catalog::active();
        self.editor = initial_block.and_then(|id| BlockEditor::new(&catalog, id));
    }

    pub fn close(&mut self, thumbs: &mut Thumbs) {
        self.target = None;
        self.search = None;
        self.editor = None;
        thumbs.cancel_pending();
    }

    pub fn ensure_search(
        &mut self,
        catalog: &Arc<BlockCatalog>,
        thumbs: &mut Thumbs,
        lang: cantera_core::UiLang,
    ) {
        let stale = self.search.as_ref().is_none_or(|s| {
            !Arc::ptr_eq(&s.catalog, catalog) || s.query != self.query || s.family != self.family
        });
        if stale {
            if self.search.is_some() {
                thumbs.cancel_pending();
            }
            let ids = crate::state::picker_blocks_localized(catalog, &self.query, None, lang)
                .into_iter()
                .filter(|b| self.family.matches(b))
                .map(|b| b.info.id.clone())
                .collect();
            self.search = Some(CatalogSearch {
                catalog: Arc::clone(catalog),
                query: self.query.clone(),
                family: self.family,
                ids,
            });
        }
    }
}

pub fn toggle_favorite(favorites: &mut Vec<String>, id: &str) -> bool {
    if let Some(pos) = favorites.iter().position(|f| f == id) {
        favorites.remove(pos);
        false
    } else {
        favorites.push(id.to_string());
        true
    }
}

pub fn push_recent(recents: &mut Vec<String>, id: &str) {
    if let Some(pos) = recents.iter().position(|r| r == id) {
        recents.remove(pos);
    }
    recents.insert(0, id.to_string());
    recents.truncate(MAX_RECENT_BLOCKS);
}

/// Ranks catalog matches for `BlockField` autocomplete: exact & prefix matches
/// appear before internal substring matches.
pub fn rank_autocomplete<'a>(
    catalog: &'a BlockCatalog,
    query: &str,
    limit: usize,
) -> Vec<&'a CatalogBlock> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return crate::state::picker_blocks(catalog, "", None)
            .into_iter()
            .take(limit)
            .collect();
    }
    let mut matches: Vec<(u8, &'a CatalogBlock)> = crate::state::picker_blocks(catalog, &q, None)
        .into_iter()
        .map(|b| {
            let short = short_id(&b.info.id).to_ascii_lowercase();
            let rank = if short == q {
                0
            } else if short.starts_with(&q) {
                1
            } else {
                2
            };
            (rank, b)
        })
        .collect();
    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.info.id.cmp(&b.1.info.id)));
    matches.into_iter().take(limit).map(|(_, b)| b).collect()
}

impl CanteraApp {
    pub(crate) fn catalog_window(&mut self, ctx: &egui::Context) {
        let Some(target) = self.catalog.target.clone() else {
            return;
        };
        let s = self.locale.strings();
        let pal = self.pal();
        let catalog = cantera_core::catalog::active();
        let title = match &target {
            CatalogTarget::ActiveBrush | CatalogTarget::FieldBinding(_) => {
                s.choose_block_title.to_string()
            }
            CatalogTarget::ReplaceMaterial { from } => {
                format!("{} {}", s.replace_title, short_id(from))
            }
        };
        let mut open = true;
        let mut chosen: Option<String> = None;
        let mut error: Option<String> = None;
        let just_opened = std::mem::take(&mut self.catalog.just_opened);

        egui::Window::new(title)
            .id(egui::Id::unique("unified_block_catalog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([460.0, 520.0])
            .min_size([320.0, 320.0])
            .show(ctx, |ui| {
                let query_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.catalog.query)
                        .hint_text(s.search_hint)
                        .desired_width(f32::INFINITY),
                );
                if just_opened {
                    query_resp.request_focus();
                }

                // Favorites & Recents strip
                if !self.favorite_blocks.is_empty() || !self.recent_blocks.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        if !self.favorite_blocks.is_empty() {
                            ui.weak(format!("★ {}", s.favorites_label));
                            for id in self.favorite_blocks.clone() {
                                if thumb_tile_button(ui, ctx, &mut self.thumbs, &id, 26.0, false)
                                    .on_hover_text(short_id(&id))
                                    .clicked()
                                {
                                    self.catalog.editor = BlockEditor::new(&catalog, &id);
                                }
                            }
                        }
                        if !self.recent_blocks.is_empty() {
                            ui.weak(s.recents_label);
                            for id in self
                                .recent_blocks
                                .iter()
                                .take(8)
                                .cloned()
                                .collect::<Vec<_>>()
                            {
                                if thumb_tile_button(ui, ctx, &mut self.thumbs, &id, 26.0, false)
                                    .on_hover_text(short_id(&id))
                                    .clicked()
                                {
                                    self.catalog.editor = BlockEditor::new(&catalog, &id);
                                }
                            }
                        }
                    });
                    ui.separator();
                }

                // Family chips with icons
                ui.horizontal_wrapped(|ui| {
                    for fam in BlockFamily::ALL {
                        let label = format!("{} {}", fam.icon(), fam.label(s));
                        ui.selectable_value(&mut self.catalog.family, fam, label);
                    }
                });
                ui.separator();

                if let Some(err) = &error {
                    ui.colored_label(pal.danger, err);
                }

                // Measure remaining rect once before laying out the footer from the bottom up,
                // then place the ScrollArea cleanly in the leftover top rect without parent cursor drift.
                let body_rect = ui.available_rect_before_wrap();
                let mut footer_h = 0.0;
                if let Some(editor) = &mut self.catalog.editor {
                    let mut footer_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(body_rect)
                            .layout(egui::Layout::bottom_up(egui::Align::Min)),
                    );
                    if ui_kit::primary_button(&mut footer_ui, &pal, None, s.apply).clicked() {
                        match editor.validated_state(&catalog) {
                            Ok(state) => chosen = Some(state),
                            Err(e) => error = Some(e),
                        }
                    }
                    if let Some(info) = catalog.get(&editor.id) {
                        if !info.info.properties.is_empty() {
                            footer_ui.horizontal_wrapped(|ui| {
                                for (key, value) in &mut editor.properties {
                                    egui::ComboBox::from_id_salt(("cat_prop", key))
                                        .selected_text(value.as_str())
                                        .show_ui(ui, |ui| {
                                            for option in &info.info.properties[key] {
                                                ui.selectable_value(value, option.clone(), option);
                                            }
                                        });
                                    ui.weak(key);
                                }
                            });
                        }
                    }
                    footer_ui.horizontal(|ui| {
                        thumb_tile_button(ui, ctx, &mut self.thumbs, &editor.id, 36.0, false);
                        ui.strong(short_id(&editor.id));
                        let is_fav = self.favorite_blocks.iter().any(|f| f == &editor.id);
                        let star = if is_fav { "★" } else { "☆" };
                        if ui
                            .small_button(star)
                            .on_hover_text(s.toggle_favorite_tip)
                            .clicked()
                        {
                            toggle_favorite(&mut self.favorite_blocks, &editor.id);
                        }
                    });
                    footer_ui.separator();
                    footer_h = footer_ui.min_rect().height() + ui.spacing().item_spacing.y;
                }

                self.catalog
                    .ensure_search(&catalog, &mut self.thumbs, self.locale.ui_lang());
                self.thumbs.begin_frame(ctx);
                let blocks = &self.catalog.search.as_ref().unwrap().ids;
                let spacing = ui.spacing().item_spacing.x;
                let cell_size = 38.0;
                let columns = adaptive_columns(body_rect.width(), cell_size, spacing);
                let rows = blocks.len().div_ceil(columns);
                let list_h = (body_rect.height() - footer_h).max(64.0);
                let list_rect =
                    Rect::from_min_size(body_rect.min, egui::vec2(body_rect.width(), list_h));
                let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(list_h)
                    .show_rows(&mut list_ui, cell_size + 4.0, rows, |ui, range| {
                        for row in range {
                            ui.horizontal(|ui| {
                                for id in blocks.iter().skip(row * columns).take(columns) {
                                    let is_sel =
                                        self.catalog.editor.as_ref().is_some_and(|e| e.id == *id);
                                    let resp = thumb_tile_button(
                                        ui,
                                        ctx,
                                        &mut self.thumbs,
                                        id,
                                        cell_size,
                                        is_sel,
                                    );
                                    if resp.on_hover_text(short_id(id)).clicked() {
                                        self.catalog.editor = BlockEditor::new(&catalog, id);
                                    }
                                }
                            });
                        }
                    });
                ui.allocate_exact_size(
                    egui::vec2(
                        body_rect.width(),
                        (list_h + footer_h).min(body_rect.height()),
                    ),
                    Sense::hover(),
                );
            });

        if let Some(id) = chosen {
            push_recent(&mut self.recent_blocks, &id);
            match target {
                CatalogTarget::ActiveBrush => {
                    self.active = Some(id);
                }
                CatalogTarget::ReplaceMaterial { from } => {
                    let cells = self.project.replace(&from, &id);
                    self.remesh_cells(&cells);
                    self.selected = Some(id);
                }
                CatalogTarget::FieldBinding(field_id) => {
                    self.catalog.pending_field_result = Some((field_id, id));
                }
            }
            open = false;
        }
        if !open {
            self.catalog.close(&mut self.thumbs);
        }
    }
}

pub fn thumb_tile_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    thumbs: &mut Thumbs,
    id: &str,
    size: f32,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    if let Some(tex) = thumbs.get(ctx, id) {
        ui.painter().image(
            tex.id(),
            rect.shrink(2.0),
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter()
            .rect_filled(rect.shrink(4.0), 4, ui.visuals().faint_bg_color);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            egui::FontId::proportional(12.0),
            ui.visuals().weak_text_color(),
        );
    }
    if selected {
        ui.painter().rect_stroke(
            rect,
            4,
            (2.0, ui.visuals().selection.bg_fill),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_toggle_and_recent_lru_caps_at_16() {
        let mut favs = Vec::new();
        assert!(toggle_favorite(&mut favs, "minecraft:stone"));
        assert_eq!(favs, ["minecraft:stone"]);
        assert!(!toggle_favorite(&mut favs, "minecraft:stone"));
        assert!(favs.is_empty());

        let mut recents = Vec::new();
        for i in 0..20 {
            push_recent(&mut recents, &format!("minecraft:block_{i}"));
        }
        assert_eq!(recents.len(), 16);
        assert_eq!(recents[0], "minecraft:block_19");
        assert_eq!(recents[15], "minecraft:block_4");

        // Re-pushing moves to front without duplicating
        push_recent(&mut recents, "minecraft:block_10");
        assert_eq!(recents.len(), 16);
        assert_eq!(recents[0], "minecraft:block_10");
    }

    #[test]
    fn autocomplete_ranks_prefix_before_substring() {
        let catalog = cantera_core::catalog::active();
        let hits = rank_autocomplete(&catalog, "stone", 8);
        assert!(!hits.is_empty());
        assert_eq!(short_id(&hits[0].info.id), "stone");
        // Prefix matches appear before internal substrings like sandstone/cobblestone
        let first_non_prefix = hits
            .iter()
            .position(|b| !short_id(&b.info.id).starts_with("stone"));
        let last_prefix = hits
            .iter()
            .rposition(|b| short_id(&b.info.id).starts_with("stone"));
        if let (Some(non_p), Some(last_p)) = (first_non_prefix, last_prefix) {
            assert!(last_p < non_p, "prefix should rank before substring");
        }
    }

    #[test]
    fn catalog_cancels_pending_thumbs_on_family_or_query_change() {
        let catalog = cantera_core::catalog::active();
        let mut state = CatalogState::default();
        let mut thumbs = Thumbs::default();
        state.ensure_search(&catalog, &mut thumbs, cantera_core::UiLang::En);
        let gen0 = thumbs.generation();
        state.family = BlockFamily::Stone;
        state.ensure_search(&catalog, &mut thumbs, cantera_core::UiLang::En);
        assert!(thumbs.generation() > gen0);
        let gen1 = thumbs.generation();
        state.query = "oak".to_string();
        state.ensure_search(&catalog, &mut thumbs, cantera_core::UiLang::En);
        assert!(thumbs.generation() > gen1);
    }
}

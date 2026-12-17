//! Scrollable edit timeline. A state index is the number of retained edits applied.

use crate::i18n::Locale;
use crate::state::Project;
use crate::ui_kit;
use cantera_core::{format_count, BlockCatalog};
use cantera_world::{EditKind, IVec3, WorldEdit, WorldEditStack};
use eframe::egui;

pub struct UndoStrip {
    max_entries: usize,
}

impl UndoStrip {
    pub fn new(max_entries: usize) -> Self {
        Self { max_entries }
    }

    /// Draw a history popover and return the chosen state index.
    pub fn show(
        &self,
        ui: &mut egui::Ui,
        history: &WorldEditStack,
        catalog: &BlockCatalog,
        locale: Locale,
    ) -> Option<usize> {
        let s = locale.strings();
        ui.menu_button(s.history_title, |ui| {
            self.timeline(ui, history, catalog, locale)
        })
        .inner
        .flatten()
    }

    /// Draw the horizontal timeline in an existing panel or popover.
    pub fn timeline(
        &self,
        ui: &mut egui::Ui,
        history: &WorldEditStack,
        catalog: &BlockCatalog,
        locale: Locale,
    ) -> Option<usize> {
        let total = history.total_len();
        let current = history.len();
        let recent: Vec<_> = history.edits().rev().take(self.max_entries).collect();
        let first = total - recent.len();
        let s = locale.strings();
        egui::ScrollArea::horizontal()
            .max_width(540.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut highlighted = None;
                    let mut picked = None;
                    let start = ui.selectable_label(current == first, s.history_start);
                    if start.hovered() {
                        highlighted = Some(first);
                    }
                    if start.clicked() {
                        picked = Some(first);
                    }
                    let mut edit_rects = Vec::with_capacity(recent.len());
                    for (offset, edit) in recent.into_iter().rev().enumerate() {
                        let index = first + offset + 1;
                        let (glyph, description) = summary(edit, catalog, locale);
                        let response = ui.add(
                            egui::Button::new((ui_kit::icon(glyph), description))
                                .selected(current == index),
                        );
                        if response.hovered() {
                            highlighted = Some(index);
                        }
                        if response.clicked() {
                            picked = Some(index);
                        }
                        edit_rects.push((index, response.rect));
                    }
                    if let Some(target) = highlighted {
                        let low = current.min(target);
                        let high = current.max(target);
                        for (index, rect) in edit_rects {
                            if (low < index && index <= high) || index == target {
                                ui.painter().rect_stroke(
                                    rect,
                                    4,
                                    ui.visuals().selection.stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }
                        }
                    }
                    if picked.is_some() {
                        ui.close_kind(egui::UiKind::Menu);
                    }
                    picked
                })
                .inner
            })
            .inner
    }

    /// Revert edits down to `index`. Returns affected cells for remeshing.
    pub fn undo_to(project: &mut Project, index: usize) -> Vec<IVec3> {
        if project.world.is_none() {
            return Vec::new();
        }
        (index..project.history.len())
            .flat_map(|_| project.undo())
            .collect()
    }

    /// Reapply edits up to `index`. Returns affected cells for remeshing.
    pub fn redo_to(project: &mut Project, index: usize) -> Vec<IVec3> {
        if project.world.is_none() || index > project.history.total_len() {
            return Vec::new();
        }
        (project.history.len()..index)
            .flat_map(|_| project.redo())
            .collect()
    }
}

fn summary(edit: &WorldEdit, catalog: &BlockCatalog, locale: Locale) -> (&'static str, String) {
    use egui_phosphor::regular as icon;
    let s = locale.strings();
    let (glyph, kind) = match edit.kind {
        EditKind::Place => (icon::CUBE, s.tool_place),
        EditKind::Remove => (icon::ERASER, s.tool_remove),
        EditKind::Paint => (icon::PAINT_BRUSH, s.tool_paint),
        EditKind::Region => (icon::SELECTION, s.history_region),
        EditKind::Replace { .. } => (icon::ARROWS_LEFT_RIGHT, s.history_replace),
    };
    let count = format_count(edit.cell_count());
    let description = match edit.primary_block() {
        Some(block) => {
            let name = catalog
                .names()
                .display_block(&block.name(), locale.ui_lang());
            format!("{kind} {name} ({count})")
        }
        None => format!("{kind} ({count})"),
    };
    (glyph, description)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{BlockId, EditedWorld, IBox, World};
    use std::sync::Arc;

    #[test]
    fn undo_strip_jump_reverts_or_reapplies_exact_edit_count() {
        let mut project = Project::new(Default::default(), Default::default());
        project.world = Some(EditedWorld::new(Arc::new(World::new())));
        let stone = BlockId::intern("stone");
        let bricks = BlockId::intern("stone_bricks");
        let a = IVec3::ZERO;
        let b = IVec3::X;
        let c = IVec3::Y;
        let first =
            project
                .world
                .as_ref()
                .unwrap()
                .plan_fill(EditKind::Region, IBox::new(a, b), stone);
        assert_eq!(first.cell_count(), 2);
        assert_eq!(first.primary_block(), Some(stone));
        project.edit(first);
        for (pos, kind) in [(a, EditKind::Paint), (c, EditKind::Place)] {
            let edit = project
                .world
                .as_ref()
                .unwrap()
                .plan_set(kind, &[(pos, bricks)]);
            project.edit(edit);
        }
        project.unsaved = false;
        let start_revision = project.revision;
        assert!(UndoStrip::redo_to(&mut project, 4).is_empty());
        assert_eq!(UndoStrip::undo_to(&mut project, 1), [c, a]);
        assert_eq!(project.revision, start_revision + 2);
        assert!(project.unsaved);
        assert_eq!(project.history.len(), 1);
        assert_eq!(project.history.total_len(), 3);
        let world = project.world.as_ref().unwrap();
        assert_eq!(world.get(a), stone);
        assert_eq!(world.get(b), stone);
        assert_eq!(world.get(c), BlockId::AIR);
        assert_eq!(
            project
                .history
                .edits()
                .map(|edit| &edit.kind)
                .collect::<Vec<_>>(),
            [&EditKind::Region, &EditKind::Paint, &EditKind::Place]
        );

        assert_eq!(UndoStrip::redo_to(&mut project, 3), [a, c]);
        assert_eq!(project.revision, start_revision + 4);
        let world = project.world.as_ref().unwrap();
        assert_eq!(world.get(a), bricks);
        assert_eq!(world.get(b), stone);
        assert_eq!(world.get(c), bricks);
        assert!(UndoStrip::undo_to(&mut project, 3).is_empty());
    }
}

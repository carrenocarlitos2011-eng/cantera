//! Editing block entities in a single selected cell.

use cantera_world::{banner, container, sign, BlockId, EditedWorld, IVec3, Result, WorldEdit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    Sign,
    Chest,
    Barrel,
    Banner,
}

pub struct EntityDialog {
    pub kind: EntityKind,
    pub pos: IVec3,
    pub lines: [String; 4],
    pub glow: bool,
    pub color: String,
    pub items: Vec<(String, u8, u8)>,
    pub patterns: Vec<(String, String)>,
    pub error: Option<String>,
}

impl EntityDialog {
    pub fn new(kind: EntityKind, pos: IVec3) -> Self {
        Self {
            kind,
            pos,
            lines: Default::default(),
            glow: false,
            color: "black".into(),
            items: Vec::new(),
            patterns: Vec::new(),
            error: None,
        }
    }

    pub fn edit(&self, world: &EditedWorld, version: i32) -> Result<WorldEdit> {
        let (block, nbt) = match self.kind {
            EntityKind::Sign => {
                let lines: Vec<_> = self.lines.iter().map(String::as_str).collect();
                (
                    "oak_sign".to_string(),
                    sign(&lines, self.glow, &self.color, false, version)?,
                )
            }
            EntityKind::Chest | EntityKind::Barrel => {
                let id = if self.kind == EntityKind::Chest {
                    "chest"
                } else {
                    "barrel"
                };
                let items: Vec<_> = self
                    .items
                    .iter()
                    .map(|(id, count, slot)| (id.as_str(), *count, *slot))
                    .collect();
                (id.to_string(), container(id, &items, version)?)
            }
            EntityKind::Banner => {
                let patterns: Vec<_> = self
                    .patterns
                    .iter()
                    .map(|(pattern, color)| (pattern.as_str(), color.as_str()))
                    .collect();
                (
                    format!("{}_banner", self.color),
                    banner(&patterns, version)?,
                )
            }
        };
        Ok(world.plan_entity(self.pos, BlockId::parse(&block)?, Some(nbt)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{World, MAX_SIGN_LINE};
    use std::sync::Arc;

    #[test]
    fn sign_line_too_long_is_error() {
        let world = EditedWorld::new(Arc::new(World::new()));
        let mut dialog = EntityDialog::new(EntityKind::Sign, IVec3::ZERO);
        dialog.lines[0] = "x".repeat(MAX_SIGN_LINE + 1);
        assert!(dialog.edit(&world, 4000).is_err());
    }

    #[test]
    fn container_rejects_duplicate_slots() {
        let world = EditedWorld::new(Arc::new(World::new()));
        let mut dialog = EntityDialog::new(EntityKind::Chest, IVec3::ZERO);
        dialog.items = vec![("stone".into(), 1, 0), ("dirt".into(), 2, 0)];
        assert!(dialog.edit(&world, 4000).is_err());
    }
}

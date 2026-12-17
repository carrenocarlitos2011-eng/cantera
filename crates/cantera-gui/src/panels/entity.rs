//! Editing block entities in a single selected cell.

use cantera_world::{
    banner, banner_pattern_name, container, sign, BlockId, CanteraError, EditedWorld, IVec3,
    Result, WorldEdit, DYES, MAX_PATTERNS,
};
use fastnbt::Value;
use std::collections::HashMap;

pub const UNSUPPORTED: &str = "entity_unsupported";
pub const CHANGED: &str = "entity_changed";
pub const VERSION_CHANGED: &str = "entity_version_changed";

pub fn error_text(error: &CanteraError, strings: &crate::i18n::Strings) -> String {
    match error {
        CanteraError::InvalidArgument(code) if code == UNSUPPORTED => {
            strings.entity_unsupported.into()
        }
        CanteraError::InvalidArgument(code) if code == CHANGED => strings.entity_changed.into(),
        CanteraError::InvalidArgument(code) if code == VERSION_CHANGED => {
            strings.entity_version_changed.into()
        }
        _ => error.to_string(),
    }
}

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
    /// Original item index for each row, so moving slots keeps item metadata.
    pub item_origins: Vec<Option<usize>>,
    pub patterns: Vec<(String, String)>,
    pub pattern_origins: Vec<Option<usize>>,
    pub new_pattern_color: String,
    pub error: Option<String>,
    original: Option<(BlockId, Value)>,
    baseline: Option<(BlockId, Option<Value>)>,
    baseline_version: Option<i32>,
}

fn unsupported() -> CanteraError {
    CanteraError::InvalidArgument(UNSUPPORTED.into())
}

fn compound(value: &Value) -> Result<&HashMap<String, Value>> {
    match value {
        Value::Compound(map) => Ok(map),
        _ => Err(unsupported()),
    }
}

fn string(value: Option<&Value>) -> Result<&str> {
    match value {
        Some(Value::String(s)) => Ok(s),
        _ => Err(unsupported()),
    }
}

fn block_base(block: BlockId) -> String {
    let name = block.name();
    name.split('[')
        .next()
        .unwrap_or("")
        .strip_prefix("minecraft:")
        .unwrap_or("")
        .to_string()
}

pub fn compatible_block(kind: EntityKind, block: BlockId) -> bool {
    let name = block_base(block);
    match kind {
        EntityKind::Sign => name.ends_with("_sign"),
        EntityKind::Chest => matches!(name.as_str(), "chest" | "trapped_chest"),
        EntityKind::Barrel => name == "barrel",
        EntityKind::Banner => name.ends_with("_banner"),
    }
}

fn banner_color(block: BlockId) -> Option<String> {
    let name = block_base(block);
    name.strip_suffix("_wall_banner")
        .or_else(|| name.strip_suffix("_banner"))
        .map(str::to_owned)
}

fn banner_pattern_fields(pattern: &HashMap<String, Value>) -> Result<(&str, &str)> {
    if pattern.contains_key("pattern") {
        let name = string(pattern.get("pattern"))?;
        let color = string(pattern.get("color"))?;
        Ok((
            name.strip_prefix("minecraft:").unwrap_or(name),
            color.strip_prefix("minecraft:").unwrap_or(color),
        ))
    } else {
        let code = string(pattern.get("Pattern"))?;
        let name = banner_pattern_name(code).ok_or_else(unsupported)?;
        let Some(Value::Int(color)) = pattern.get("Color") else {
            return Err(unsupported());
        };
        let color = DYES.get(*color as usize).ok_or_else(unsupported)?;
        Ok((name, *color))
    }
}

fn recolor_banner(block: BlockId, color: &str) -> Result<BlockId> {
    let current = block.name();
    let (base, properties) = current
        .split_once('[')
        .map_or((&*current, ""), |(base, properties)| (base, properties));
    let suffix = if base.ends_with("_wall_banner") {
        "wall_banner"
    } else {
        "banner"
    };
    let name = if properties.is_empty() {
        format!("{color}_{suffix}")
    } else {
        format!("{color}_{suffix}[{properties}")
    };
    BlockId::parse(&name)
}

fn sign_text(value: &Value, version: i32) -> Result<String> {
    let Value::String(s) = value else {
        return Err(unsupported());
    };
    if version < 4325 {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(s) {
            if json.get("extra").is_some() {
                return Err(unsupported());
            }
            return json
                .as_str()
                .or_else(|| json.get("text").and_then(|v| v.as_str()))
                .map(str::to_owned)
                .ok_or_else(unsupported);
        }
    }
    Ok(s.clone())
}

/// Change the fields exposed in the dialog and retain all other entity data.
fn merge_entity(
    kind: EntityKind,
    old: &Value,
    generated: Value,
    lines: &[String; 4],
    item_origins: &[Option<usize>],
    pattern_origins: &[Option<usize>],
    version: i32,
) -> Result<Value> {
    let Value::Compound(mut merged) = old.clone() else {
        return Err(unsupported());
    };
    let Value::Compound(mut fresh) = generated else {
        return Err(unsupported());
    };
    match kind {
        EntityKind::Sign => {
            let Value::Compound(front) = merged.get_mut("front_text").ok_or_else(unsupported)?
            else {
                return Err(unsupported());
            };
            let Value::Compound(mut new_front) =
                fresh.remove("front_text").ok_or_else(unsupported)?
            else {
                return Err(unsupported());
            };
            let Value::List(new_messages) = new_front.remove("messages").ok_or_else(unsupported)?
            else {
                return Err(unsupported());
            };
            let Value::List(messages) = front.get_mut("messages").ok_or_else(unsupported)? else {
                return Err(unsupported());
            };
            for ((old, new), line) in messages.iter_mut().zip(new_messages).zip(lines) {
                if sign_text(old, version)? != *line {
                    let preserved = match (&*old, version < 4325) {
                        (Value::String(raw), true) => {
                            serde_json::from_str::<serde_json::Value>(raw)
                                .ok()
                                .and_then(|mut json| {
                                    let map = json.as_object_mut()?;
                                    if !map.contains_key("text") || map.contains_key("extra") {
                                        return None;
                                    }
                                    map.insert(
                                        "text".into(),
                                        serde_json::Value::String(line.clone()),
                                    );
                                    serde_json::to_string(&json).ok().map(Value::String)
                                })
                        }
                        _ => None,
                    };
                    *old = preserved.unwrap_or(new);
                }
            }
            front.extend(new_front);
        }
        EntityKind::Chest | EntityKind::Barrel => {
            let old_items = match merged.remove("Items") {
                Some(Value::List(items)) => items,
                None => Vec::new(),
                _ => return Err(unsupported()),
            };
            let Some(Value::List(new_items)) = fresh.remove("Items") else {
                return Err(unsupported());
            };
            let mut items = Vec::with_capacity(new_items.len());
            for (index, item) in new_items.into_iter().enumerate() {
                let Value::Compound(new_map) = item else {
                    return Err(unsupported());
                };
                let previous = item_origins
                    .get(index)
                    .and_then(|origin| *origin)
                    .and_then(|i| old_items.get(i))
                    .and_then(|item| compound(item).ok())
                    .filter(|old| {
                        let old_id = string(old.get("id")).ok();
                        let new_id = string(new_map.get("id")).ok();
                        old_id.map(|id| id.strip_prefix("minecraft:").unwrap_or(id))
                            == new_id.map(|id| id.strip_prefix("minecraft:").unwrap_or(id))
                    });
                let mut combined = previous.cloned().unwrap_or_default();
                combined.remove("count");
                combined.remove("Count");
                combined.extend(new_map);
                items.push(Value::Compound(combined));
            }
            merged.insert("Items".into(), Value::List(items));
        }
        EntityKind::Banner => {
            let old_patterns = match merged
                .remove("patterns")
                .or_else(|| merged.remove("Patterns"))
            {
                Some(Value::List(items)) => items,
                None => Vec::new(),
                _ => return Err(unsupported()),
            };
            merged.remove("Patterns");
            for key in ["patterns", "Patterns"] {
                if let Some(Value::List(patterns)) = fresh.remove(key) {
                    let mut result = Vec::with_capacity(patterns.len());
                    for (index, pattern) in patterns.into_iter().enumerate() {
                        let Value::Compound(new_map) = pattern else {
                            return Err(unsupported());
                        };
                        let previous = pattern_origins
                            .get(index)
                            .and_then(|origin| *origin)
                            .and_then(|i| old_patterns.get(i))
                            .and_then(|item| compound(item).ok());
                        let mut combined = previous.cloned().unwrap_or_default();
                        for field in ["pattern", "color", "Pattern", "Color"] {
                            combined.remove(field);
                        }
                        combined.extend(new_map);
                        result.push(Value::Compound(combined));
                    }
                    merged.insert(key.into(), Value::List(result));
                }
            }
        }
    }
    Ok(Value::Compound(merged))
}

impl EntityDialog {
    pub fn add_pattern(&mut self, pattern: &str) {
        if self.patterns.len() >= MAX_PATTERNS {
            return;
        }
        self.patterns
            .push((pattern.to_owned(), self.new_pattern_color.clone()));
        self.pattern_origins.push(None);
    }

    pub fn remove_pattern(&mut self, index: usize) {
        if index < self.patterns.len() {
            self.patterns.remove(index);
            self.pattern_origins.remove(index);
        }
    }

    pub fn move_pattern(&mut self, from: usize, to: usize) {
        if from < self.patterns.len() && to < self.patterns.len() && from != to {
            self.patterns.swap(from, to);
            self.pattern_origins.swap(from, to);
        }
    }

    pub fn clear_patterns(&mut self) {
        self.patterns.clear();
        self.pattern_origins.clear();
    }

    pub fn new(kind: EntityKind, pos: IVec3) -> Self {
        Self {
            kind,
            pos,
            lines: Default::default(),
            glow: false,
            color: "black".into(),
            items: Vec::new(),
            item_origins: Vec::new(),
            patterns: Vec::new(),
            pattern_origins: Vec::new(),
            new_pattern_color: "white".into(),
            error: None,
            original: None,
            baseline: None,
            baseline_version: None,
        }
    }

    /// Load editable fields without discarding data that this dialog cannot show.
    pub fn from_world(
        kind: EntityKind,
        pos: IVec3,
        world: &EditedWorld,
        version: i32,
    ) -> Result<Self> {
        let mut dialog = Self::new(kind, pos);
        dialog.baseline = Some((world.get(pos), world.entity(pos).cloned()));
        dialog.baseline_version = Some(version);
        if kind == EntityKind::Banner {
            if let Some(color) = banner_color(world.get(pos)) {
                dialog.color = color;
            } else {
                dialog.color = "white".into();
            }
            if dialog.color == "white" {
                dialog.new_pattern_color = "black".into();
            }
        }
        let Some(value) = world.entity(pos) else {
            return Ok(dialog);
        };
        let map = compound(value)?;
        let id = string(map.get("id"))?
            .strip_prefix("minecraft:")
            .unwrap_or(string(map.get("id"))?);
        let matches = match kind {
            EntityKind::Sign => matches!(id, "sign" | "hanging_sign"),
            EntityKind::Chest => id == "chest",
            EntityKind::Barrel => id == "barrel",
            EntityKind::Banner => id == "banner",
        };
        if !matches {
            return Ok(dialog);
        }
        match kind {
            EntityKind::Sign => {
                let front = compound(map.get("front_text").ok_or_else(unsupported)?)?;
                let Some(Value::List(messages)) = front.get("messages") else {
                    return Err(unsupported());
                };
                if messages.len() != 4 {
                    return Err(unsupported());
                }
                for (line, message) in dialog.lines.iter_mut().zip(messages) {
                    *line = sign_text(message, version)?;
                }
                dialog.color = string(front.get("color"))?.to_owned();
                dialog.glow =
                    matches!(front.get("has_glowing_text"), Some(Value::Byte(n)) if *n != 0);
            }
            EntityKind::Chest | EntityKind::Barrel => {
                if map.contains_key("LootTable") {
                    return Err(unsupported());
                }
                let items = match map.get("Items") {
                    Some(Value::List(items)) => items.as_slice(),
                    None => &[],
                    _ => return Err(unsupported()),
                };
                for (index, item) in items.iter().enumerate() {
                    let item = compound(item)?;
                    let name = string(item.get("id"))?.to_owned();
                    let slot = match item.get("Slot") {
                        Some(Value::Byte(n)) if *n >= 0 => *n as u8,
                        _ => return Err(unsupported()),
                    };
                    let count = match item.get("count").or_else(|| item.get("Count")) {
                        Some(Value::Int(n)) if (1..=64).contains(n) => *n as u8,
                        Some(Value::Byte(n)) if (1..=64).contains(n) => *n as u8,
                        _ => return Err(unsupported()),
                    };
                    dialog.items.push((name, count, slot));
                    dialog.item_origins.push(Some(index));
                }
            }
            EntityKind::Banner => {
                dialog.color = banner_color(world.get(pos)).ok_or_else(unsupported)?;
                let patterns = match map.get("patterns").or_else(|| map.get("Patterns")) {
                    Some(Value::List(items)) => items.as_slice(),
                    None => &[],
                    _ => return Err(unsupported()),
                };
                for (index, pattern) in patterns.iter().enumerate() {
                    let pattern = compound(pattern)?;
                    let (name, color) = banner_pattern_fields(pattern)?;
                    dialog.patterns.push((name.to_owned(), color.to_owned()));
                    dialog.pattern_origins.push(Some(index));
                }
            }
        }
        dialog.original = Some((world.get(pos), value.clone()));
        Ok(dialog)
    }

    pub fn edit(&self, world: &EditedWorld, version: i32) -> Result<WorldEdit> {
        if self.baseline_version.is_some_and(|old| old != version) {
            return Err(CanteraError::InvalidArgument(VERSION_CHANGED.into()));
        }
        if let Some((block, nbt)) = &self.baseline {
            if world.get(self.pos) != *block || world.entity(self.pos) != nbt.as_ref() {
                return Err(CanteraError::InvalidArgument(CHANGED.into()));
            }
        }
        let (block, nbt) = match self.kind {
            EntityKind::Sign => {
                let lines: Vec<_> = self.lines.iter().map(String::as_str).collect();
                (
                    "oak_sign".to_string(),
                    sign(
                        &lines,
                        self.glow,
                        &self.color,
                        self.baseline
                            .as_ref()
                            .is_some_and(|(block, _)| block_base(*block).contains("hanging_sign")),
                        version,
                    )?,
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
        if let Some((original_block, original_nbt)) = &self.original {
            let block = if self.kind == EntityKind::Banner {
                recolor_banner(*original_block, &self.color)?
            } else {
                *original_block
            };
            let nbt = merge_entity(
                self.kind,
                original_nbt,
                nbt,
                &self.lines,
                &self.item_origins,
                &self.pattern_origins,
                version,
            )?;
            return Ok(world.plan_entity(self.pos, block, Some(nbt)));
        }
        let existing = self
            .baseline
            .as_ref()
            .map(|(block, _)| *block)
            .filter(|block| compatible_block(self.kind, *block));
        let block = match (existing, self.kind) {
            (Some(block), EntityKind::Banner) => recolor_banner(block, &self.color)?,
            (Some(block), _) => block,
            (None, _) => BlockId::parse(&block)?,
        };
        Ok(world.plan_entity(self.pos, block, Some(nbt)))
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

    #[test]
    fn reopening_sign_keeps_text_orientation_and_back_side() {
        let mut base = World::new();
        let block = BlockId::parse("birch_wall_sign[facing=east]").unwrap();
        base.set(IVec3::ZERO, block);
        let mut nbt = sign(&["hello"], true, "red", false, 4000).unwrap();
        if let fastnbt::Value::Compound(map) = &mut nbt {
            map.insert("custom".into(), fastnbt::Value::String("keep".into()));
        }
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let dialog = EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4000).unwrap();
        assert_eq!(dialog.lines[0], "hello");
        assert!(dialog.glow);
        assert_eq!(dialog.color, "red");
        let edit = dialog.edit(&world, 4000).unwrap();
        world.apply(&edit);
        assert_eq!(world.get(IVec3::ZERO), block);
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn reopening_chest_keeps_items_and_facing() {
        let mut base = World::new();
        let block = BlockId::parse("chest[facing=east]").unwrap();
        base.set(IVec3::ZERO, block);
        let nbt = container("chest", &[("bread", 4, 5)], 4000).unwrap();
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let dialog =
            EntityDialog::from_world(EntityKind::Chest, IVec3::ZERO, &world, 4000).unwrap();
        assert_eq!(dialog.items, vec![("minecraft:bread".into(), 4, 5)]);
        world.apply(&dialog.edit(&world, 4000).unwrap());
        assert_eq!(world.get(IVec3::ZERO), block);
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn changing_item_count_preserves_item_metadata() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("chest").unwrap());
        let mut nbt = container("chest", &[("bread", 4, 5)], 4000).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        let Some(Value::List(items)) = map.get_mut("Items") else {
            panic!()
        };
        let Value::Compound(item) = &mut items[0] else {
            panic!()
        };
        item.insert("custom".into(), Value::String("keep".into()));
        base.set_entity(IVec3::ZERO, nbt);
        let mut world = EditedWorld::new(Arc::new(base));
        let mut dialog =
            EntityDialog::from_world(EntityKind::Chest, IVec3::ZERO, &world, 4000).unwrap();
        dialog.items[0].1 = 8;
        dialog.items[0].2 = 6;
        world.apply(&dialog.edit(&world, 4000).unwrap());
        let entity = world.materialize();
        let map = compound(entity.entity(IVec3::ZERO).unwrap()).unwrap();
        let Some(Value::List(items)) = map.get("Items") else {
            panic!()
        };
        let item = compound(&items[0]).unwrap();
        assert_eq!(item.get("custom"), Some(&Value::String("keep".into())));
        assert_eq!(item.get("count"), Some(&Value::Int(8)));
        assert_eq!(item.get("Slot"), Some(&Value::Byte(6)));
    }

    #[test]
    fn reopening_legacy_banner_keeps_patterns_and_rotation() {
        let mut base = World::new();
        let block = BlockId::parse("red_banner[rotation=5]").unwrap();
        let nbt = banner(&[("stripe_top", "white")], 3700).unwrap();
        base.set(IVec3::ZERO, block);
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let dialog =
            EntityDialog::from_world(EntityKind::Banner, IVec3::ZERO, &world, 3700).unwrap();
        assert_eq!(dialog.color, "red");
        assert_eq!(dialog.patterns, vec![("stripe_top".into(), "white".into())]);
        world.apply(&dialog.edit(&world, 3700).unwrap());
        assert_eq!(world.get(IVec3::ZERO), block);
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn modern_sign_keeps_json_looking_plain_text() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("oak_sign").unwrap());
        let text = r#"{"text":"abc"}"#;
        let nbt = sign(&[text], false, "black", false, 4500).unwrap();
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let dialog = EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4500).unwrap();
        assert_eq!(dialog.lines[0], text);
        world.apply(&dialog.edit(&world, 4500).unwrap());
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn dialog_refuses_to_overwrite_a_changed_cell() {
        let mut world = EditedWorld::new(Arc::new(World::new()));
        let dialog = EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4000).unwrap();
        let edit = world.plan_set(
            cantera_world::EditKind::Paint,
            &[(IVec3::ZERO, BlockId::parse("stone").unwrap())],
        );
        world.apply(&edit);
        assert!(dialog.edit(&world, 4000).is_err());
    }

    #[test]
    fn banner_color_change_preserves_wall_facing_and_patterns() {
        let mut base = World::new();
        let block = BlockId::parse("red_wall_banner[facing=east]").unwrap();
        let nbt = banner(&[("stripe_top", "white")], 4500).unwrap();
        base.set(IVec3::ZERO, block);
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let mut dialog =
            EntityDialog::from_world(EntityKind::Banner, IVec3::ZERO, &world, 4500).unwrap();
        dialog.color = "blue".into();
        world.apply(&dialog.edit(&world, 4500).unwrap());
        assert_eq!(
            world.get(IVec3::ZERO),
            BlockId::parse("blue_wall_banner[facing=east]").unwrap()
        );
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn banner_pattern_edit_keeps_metadata_on_unchanged_patterns() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("red_banner").unwrap());
        let mut nbt = banner(&[("stripe_top", "white")], 4500).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        let Some(Value::List(patterns)) = map.get_mut("patterns") else {
            panic!()
        };
        let Value::Compound(pattern) = &mut patterns[0] else {
            panic!()
        };
        pattern.insert("custom".into(), Value::String("keep".into()));
        base.set_entity(IVec3::ZERO, nbt);
        let mut world = EditedWorld::new(Arc::new(base));
        let mut dialog =
            EntityDialog::from_world(EntityKind::Banner, IVec3::ZERO, &world, 4500).unwrap();
        dialog.patterns.push(("cross".into(), "blue".into()));
        world.apply(&dialog.edit(&world, 4500).unwrap());
        let result = world.materialize();
        let entity = compound(result.entity(IVec3::ZERO).unwrap()).unwrap();
        let Some(Value::List(patterns)) = entity.get("patterns") else {
            panic!()
        };
        assert_eq!(
            compound(&patterns[0]).unwrap().get("custom"),
            Some(&Value::String("keep".into()))
        );
    }

    #[test]
    fn banner_pattern_metadata_survives_version_conversion() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("red_banner").unwrap());
        let mut nbt = banner(&[("stripe_top", "white")], 3700).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        let Some(Value::List(patterns)) = map.get_mut("Patterns") else {
            panic!()
        };
        let Value::Compound(pattern) = &mut patterns[0] else {
            panic!()
        };
        pattern.insert("custom".into(), Value::String("keep".into()));
        base.set_entity(IVec3::ZERO, nbt);
        let mut world = EditedWorld::new(Arc::new(base));
        let dialog =
            EntityDialog::from_world(EntityKind::Banner, IVec3::ZERO, &world, 4500).unwrap();
        world.apply(&dialog.edit(&world, 4500).unwrap());
        let result = world.materialize();
        let entity = compound(result.entity(IVec3::ZERO).unwrap()).unwrap();
        let Some(Value::List(patterns)) = entity.get("patterns") else {
            panic!()
        };
        assert_eq!(
            compound(&patterns[0]).unwrap().get("custom"),
            Some(&Value::String("keep".into()))
        );
    }

    #[test]
    fn updating_old_sign_preserves_style_and_back_text() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("oak_sign").unwrap());
        let mut nbt = sign(&["old"], false, "black", false, 4000).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        let Some(Value::Compound(front)) = map.get_mut("front_text") else {
            panic!()
        };
        let Some(Value::List(messages)) = front.get_mut("messages") else {
            panic!()
        };
        messages[0] = Value::String(r#"{"text":"old","bold":true}"#.into());
        let back = map.get("back_text").cloned();
        base.set_entity(IVec3::ZERO, nbt);
        let mut world = EditedWorld::new(Arc::new(base));
        let mut dialog =
            EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4000).unwrap();
        dialog.lines[0] = "new".into();
        world.apply(&dialog.edit(&world, 4000).unwrap());
        let result = world.materialize();
        let map = compound(result.entity(IVec3::ZERO).unwrap()).unwrap();
        assert_eq!(map.get("back_text"), back.as_ref());
        let front = compound(map.get("front_text").unwrap()).unwrap();
        let Some(Value::List(messages)) = front.get("messages") else {
            panic!()
        };
        let Value::String(json) = &messages[0] else {
            panic!()
        };
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(json["text"], "new");
        assert_eq!(json["bold"], true);
    }

    #[test]
    fn unsupported_loot_table_is_not_silently_overwritten() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("chest").unwrap());
        let mut nbt = container("chest", &[], 4000).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        map.insert(
            "LootTable".into(),
            Value::String("minecraft:chests/simple_dungeon".into()),
        );
        base.set_entity(IVec3::ZERO, nbt.clone());
        let world = EditedWorld::new(Arc::new(base));
        assert!(EntityDialog::from_world(EntityKind::Chest, IVec3::ZERO, &world, 4000).is_err());
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn complex_legacy_sign_text_is_refused_without_overwriting() {
        let mut base = World::new();
        base.set(IVec3::ZERO, BlockId::parse("oak_sign").unwrap());
        let mut nbt = sign(&["hello"], false, "black", false, 4000).unwrap();
        let Value::Compound(map) = &mut nbt else {
            panic!()
        };
        let Some(Value::Compound(front)) = map.get_mut("front_text") else {
            panic!()
        };
        let Some(Value::List(messages)) = front.get_mut("messages") else {
            panic!()
        };
        messages[0] = Value::String(r#"[{"text":"hello"},{"text":"world"}]"#.into());
        base.set_entity(IVec3::ZERO, nbt.clone());
        let world = EditedWorld::new(Arc::new(base));
        assert!(EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4000).is_err());
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn adding_text_to_uninitialized_hanging_sign_keeps_its_state() {
        let mut base = World::new();
        let block = BlockId::parse("oak_wall_hanging_sign[facing=east]").unwrap();
        base.set(IVec3::ZERO, block);
        let mut world = EditedWorld::new(Arc::new(base));
        let mut dialog =
            EntityDialog::from_world(EntityKind::Sign, IVec3::ZERO, &world, 4500).unwrap();
        dialog.lines[0] = "hello".into();
        world.apply(&dialog.edit(&world, 4500).unwrap());
        assert_eq!(world.get(IVec3::ZERO), block);
        let result = world.materialize();
        let nbt = compound(result.entity(IVec3::ZERO).unwrap()).unwrap();
        assert_eq!(string(nbt.get("id")).unwrap(), "minecraft:hanging_sign");
    }
}

//! Localized command index and fuzzy search for the command palette.

use crate::i18n::Locale;
use crate::theme::{AccentPreset, ThemePreset, SCALE_MAX, SCALE_MIN, SCALE_STEP};
use crate::tools::Tool;
use crate::ui::export_hub::ExportFormatCard;
use crate::workspaces::WorkspacePreset;
use cantera_core::{active_catalog, BlockCatalog};
use cantera_world::BlockId;
use glam::IVec3;
use std::borrow::Cow;
use std::cmp::Reverse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteDialog {
    Open,
    SaveProjectAs,
    Settings,
    ExportHub,
    SavePicture,
    SaveTemplate,
    Catalog,
    Shape,
    Weather,
    Terrain,
    Road,
    Paste,
    Agent,
    AgentGuide,
    Stats,
    Warnings,
    GameTextures,
    Sign,
    Chest,
    Barrel,
    Banner,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaletteAction {
    Tool(Tool),
    Dialog(PaletteDialog),
    Export(ExportFormatCard),
    Theme(ThemePreset),
    Accent(AccentPreset),
    Scale(f32),
    Workspace(WorkspacePreset),
    Block(BlockId),
    Goto(IVec3),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaletteMatch<'a> {
    pub label: Cow<'a, str>,
    pub action: PaletteAction,
}

struct Command {
    label: String,
    action: PaletteAction,
    search_keys: Vec<Vec<char>>,
}

pub struct CommandPalette {
    locale: Locale,
    commands: Vec<Command>,
}

impl CommandPalette {
    /// Rebuild after changing locale or replacing the active catalog.
    pub fn new(locale: Locale) -> Self {
        Self::from_catalog(locale, &active_catalog())
    }

    pub fn from_catalog(locale: Locale, catalog: &BlockCatalog) -> Self {
        let s = locale.strings();
        let mut commands = Vec::new();
        let mut add = |action, label: String, alias: Option<&str>| {
            let search_keys = std::iter::once(label.as_str())
                .chain(alias)
                .map(normalize)
                .collect();
            commands.push(Command {
                label,
                action,
                search_keys,
            });
        };
        for tool in Tool::ALL {
            add(PaletteAction::Tool(tool), tool.label(s).into(), None);
        }
        use PaletteDialog as Dialog;
        for (dialog, label) in [
            (Dialog::Open, s.open),
            (Dialog::SaveProjectAs, s.save_project_as),
            (Dialog::Settings, s.settings),
            (Dialog::ExportHub, s.export),
            (Dialog::SavePicture, s.save_picture),
            (Dialog::SaveTemplate, s.save_template),
            (Dialog::Catalog, s.open_catalog_tip),
            (Dialog::Shape, s.shape),
            (Dialog::Weather, s.weather),
            (Dialog::Terrain, s.terrain),
            (Dialog::Road, s.road),
            (Dialog::Paste, s.paste),
            (Dialog::Agent, s.agent),
            (Dialog::AgentGuide, s.agent_guide),
            (Dialog::Stats, s.stats),
            (Dialog::Warnings, s.warnings_title),
            (Dialog::GameTextures, s.game_textures_title),
            (Dialog::Sign, s.entity_sign),
            (Dialog::Chest, s.entity_chest),
            (Dialog::Barrel, s.entity_barrel),
            (Dialog::Banner, s.entity_banner),
        ] {
            add(PaletteAction::Dialog(dialog), label.into(), None);
        }
        use ExportFormatCard as Format;
        for (format, label) in [
            (Format::Schem, s.exp_schem_title),
            (Format::Litematic, s.exp_litematic_title),
            (Format::SplitLitematic, s.exp_parts_title),
            (Format::StructureNbt, s.exp_nbt_title),
            (Format::AnvilWorld, s.exp_anvil_title),
            (Format::MaterialsList, s.exp_materials_title),
        ] {
            add(
                PaletteAction::Export(format),
                qualified(s.export_hub_title, label),
                Some(label),
            );
        }
        for (theme, label) in [
            (ThemePreset::WarmDark, s.theme_dark),
            (ThemePreset::CreamLight, s.theme_light),
            (ThemePreset::CoolSlate, s.theme_cool_slate),
            (ThemePreset::OledBlack, s.theme_oled_black),
            (ThemePreset::SandLight, s.theme_sand_light),
        ] {
            add(
                PaletteAction::Theme(theme),
                qualified(s.palette_theme, label),
                Some(label),
            );
        }
        for (accent, label) in [
            (AccentPreset::Terracotta, s.accent_terracotta),
            (AccentPreset::Emerald, s.accent_emerald),
            (AccentPreset::Amber, s.accent_amber),
            (AccentPreset::Cobalt, s.accent_cobalt),
            (AccentPreset::Coral, s.accent_coral),
        ] {
            add(
                PaletteAction::Accent(accent),
                qualified(s.accent_label, label),
                Some(label),
            );
        }
        let scale_steps = ((SCALE_MAX - SCALE_MIN) / SCALE_STEP).round() as u32;
        for step in 0..=scale_steps {
            let scale = SCALE_MIN + step as f32 * SCALE_STEP;
            let percentage = format!("{:.0}%", scale * 100.0);
            add(
                PaletteAction::Scale(scale),
                qualified(s.ui_scale, &percentage),
                Some(&percentage),
            );
        }
        for workspace in WorkspacePreset::ALL {
            let label = workspace.label(s);
            add(
                PaletteAction::Workspace(workspace),
                qualified(s.palette_workspace, label),
                Some(label),
            );
        }
        for block in catalog.blocks() {
            let id = &block.info.id;
            let label = catalog.names().display_block(id, locale.ui_lang());
            let bare_id = id.strip_prefix("minecraft:").unwrap_or(id);
            add(
                PaletteAction::Block(BlockId::intern(id)),
                label,
                Some(bare_id),
            );
        }
        Self { locale, commands }
    }

    pub fn rank_commands(&self, query: &str, limit: usize) -> Vec<PaletteMatch<'_>> {
        if limit == 0 {
            return Vec::new();
        }
        if let Some(pos) = parse_coordinates(query) {
            let IVec3 { x, y, z } = pos;
            let label = format!("{} ({x}, {y}, {z})", self.locale.strings().palette_goto);
            return vec![PaletteMatch {
                label: Cow::Owned(label),
                action: PaletteAction::Goto(pos),
            }];
        }
        let query = normalize(query);
        let words: Vec<_> = query
            .split(|&ch| ch == ' ')
            .filter(|word| !word.is_empty())
            .collect();
        let mut ranked: Vec<_> = self
            .commands
            .iter()
            .filter_map(|command| {
                let score = command
                    .search_keys
                    .iter()
                    .filter_map(|key| {
                        words
                            .iter()
                            .map(|word| fuzzy_score(key, word))
                            .sum::<Option<i32>>()
                    })
                    .max()?;
                Some((score, command))
            })
            .collect();
        // Stable ties retain the task-oriented index order ahead of catalog blocks.
        ranked.sort_by_key(|(score, _)| Reverse(*score));
        ranked
            .into_iter()
            .take(limit)
            .map(|(_, command)| PaletteMatch {
                label: Cow::Borrowed(&command.label),
                action: command.action,
            })
            .collect()
    }
}

fn qualified(category: &str, label: &str) -> String {
    format!("{category} · {label}")
}

fn parse_coordinates(query: &str) -> Option<IVec3> {
    let mut words = query.split_whitespace();
    let first = words.next()?;
    let x = if first.eq_ignore_ascii_case("goto") {
        words.next()?
    } else {
        first
    };
    let pos = IVec3::new(
        x.parse().ok()?,
        words.next()?.parse().ok()?,
        words.next()?.parse().ok()?,
    );
    words.next().is_none().then_some(pos)
}

fn normalize(text: &str) -> Vec<char> {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            ch if ch.is_alphanumeric() => ch,
            _ => ' ',
        })
        .collect()
}

fn fuzzy_score(key: &[char], word: &[char]) -> Option<i32> {
    key.iter()
        .enumerate()
        .filter(|&(_, ch)| *ch == word[0])
        .filter_map(|(start, _)| {
            let mut score = if start == 0 {
                24
            } else if key[start - 1] == ' ' {
                14
            } else {
                0
            };
            let mut end = start + 1;
            for ch in &word[1..] {
                let gap = key[end..].iter().position(|candidate| candidate == ch)?;
                let index = end + gap;
                score += if gap == 0 {
                    8
                } else if key[index - 1] == ' ' {
                    5
                } else {
                    0
                };
                score -= gap.min(8) as i32;
                end = index + 1;
            }
            if end == key.len() || key[end] == ' ' {
                score += 4;
            }
            Some(score)
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_fuzzy_search_and_goto_coordinates() {
        let catalog = BlockCatalog::bundled();
        let es = CommandPalette::from_catalog(Locale::Es, &catalog);
        assert_eq!(
            es.rank_commands("clm", 1)[0].action,
            PaletteAction::Dialog(PaletteDialog::Weather)
        );
        assert_eq!(
            es.rank_commands("acento ambar", 1)[0].action,
            PaletteAction::Accent(AccentPreset::Amber)
        );
        let en = CommandPalette::from_catalog(Locale::En, &catalog);
        assert_eq!(
            en.rank_commands("stone_bricks", 1)[0].action,
            PaletteAction::Block(BlockId::intern("stone_bricks"))
        );
        assert!(en
            .rank_commands("export schematic", 12)
            .iter()
            .any(|m| m.action == PaletteAction::Export(ExportFormatCard::Schem)));
        assert!(
            fuzzy_score(&normalize("stone bricks"), &normalize("br"))
                > fuzzy_score(&normalize("debris"), &normalize("br"))
        );
        let pos = IVec3::new(12, 64, -30);
        for query in ["12 64 -30", " GOTO  12 64 -30 "] {
            let hits = es.rank_commands(query, 4);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].action, PaletteAction::Goto(pos));
            assert_eq!(hits[0].label, "Saltar a (12, 64, -30)");
        }
        assert_eq!(parse_coordinates("goto 12 64 -30 0"), None);
        assert_eq!(parse_coordinates("2147483648 64 -30"), None);
        assert!(en.rank_commands("12 64 -30", 0).is_empty());
    }
}

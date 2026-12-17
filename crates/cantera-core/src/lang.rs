//! Localized block, item, dye, banner pattern, and blockstate names loaded
//! from Minecraft client `.jar`s and resource packs, with human-readable
//! fallbacks and accent-insensitive bilingual search.

use crate::assets::open_zip;
use crate::blockstate;
use crate::error::Result;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const LANG_EN_US: &str = "assets/minecraft/lang/en_us.json";
const LANG_ES_ES: &str = "assets/minecraft/lang/es_es.json";
const LANG_ES_MX: &str = "assets/minecraft/lang/es_mx.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiLang {
    #[default]
    En,
    Es,
}

impl UiLang {
    fn other(self) -> Self {
        match self {
            UiLang::En => UiLang::Es,
            UiLang::Es => UiLang::En,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChip {
    pub key: String,
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct BlockNames {
    en: HashMap<String, String>,
    es: HashMap<String, String>,
}

impl BlockNames {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Loads `en_us.json` and `es_es.json` (with `es_mx.json` fallback) from
    /// `.jar`s and resource packs. Later archives override earlier ones.
    pub fn from_archives(jars: &[PathBuf], packs: &[PathBuf]) -> Result<Self> {
        let mut names = Self::default();
        for path in jars.iter().chain(packs.iter()) {
            load_archive_lang(path, &mut names)?;
        }
        Ok(names)
    }

    fn map(&self, lang: UiLang) -> &HashMap<String, String> {
        match lang {
            UiLang::En => &self.en,
            UiLang::Es => &self.es,
        }
    }

    pub fn display_block(&self, id: &str, lang: UiLang) -> String {
        let base = blockstate::base_id(id);
        let name = base.strip_prefix("minecraft:").unwrap_or(base);
        let key = format!("block.minecraft.{name}");
        if let Some(found) = self.map(lang).get(&key) {
            return found.clone();
        }
        humanize_snake_case(name, lang)
    }

    pub fn display_item(&self, id: &str, lang: UiLang) -> String {
        let base = blockstate::base_id(id);
        let name = base.strip_prefix("minecraft:").unwrap_or(base);
        let item_key = format!("item.minecraft.{name}");
        if let Some(found) = self.map(lang).get(&item_key) {
            return found.clone();
        }
        let block_key = format!("block.minecraft.{name}");
        if let Some(found) = self.map(lang).get(&block_key) {
            return found.clone();
        }
        humanize_snake_case(name, lang)
    }

    pub fn display_dye(&self, color: &str, lang: UiLang) -> &'static str {
        let clean = color
            .strip_prefix("minecraft:")
            .unwrap_or(color)
            .strip_suffix("_dye")
            .unwrap_or_else(|| color.strip_prefix("minecraft:").unwrap_or(color));
        match (clean, lang) {
            ("white", UiLang::En) => "White",
            ("white", UiLang::Es) => "Blanco",
            ("orange", UiLang::En) => "Orange",
            ("orange", UiLang::Es) => "Naranja",
            ("magenta", UiLang::En) => "Magenta",
            ("magenta", UiLang::Es) => "Magenta",
            ("light_blue", UiLang::En) => "Light Blue",
            ("light_blue", UiLang::Es) => "Azul claro",
            ("yellow", UiLang::En) => "Yellow",
            ("yellow", UiLang::Es) => "Amarillo",
            ("lime", UiLang::En) => "Lime",
            ("lime", UiLang::Es) => "Verde lima",
            ("pink", UiLang::En) => "Pink",
            ("pink", UiLang::Es) => "Rosa",
            ("gray", UiLang::En) => "Gray",
            ("gray", UiLang::Es) => "Gris",
            ("light_gray", UiLang::En) => "Light Gray",
            ("light_gray", UiLang::Es) => "Gris claro",
            ("cyan", UiLang::En) => "Cyan",
            ("cyan", UiLang::Es) => "Cian",
            ("purple", UiLang::En) => "Purple",
            ("purple", UiLang::Es) => "Morado",
            ("blue", UiLang::En) => "Blue",
            ("blue", UiLang::Es) => "Azul",
            ("brown", UiLang::En) => "Brown",
            ("brown", UiLang::Es) => "Marrón",
            ("green", UiLang::En) => "Green",
            ("green", UiLang::Es) => "Verde",
            ("red", UiLang::En) => "Red",
            ("red", UiLang::Es) => "Rojo",
            ("black", UiLang::En) => "Black",
            ("black", UiLang::Es) => "Negro",
            _ => "?",
        }
    }

    pub fn display_banner_pattern(&self, code: &str, lang: UiLang) -> String {
        let name = code.strip_prefix("minecraft:").unwrap_or(code);
        let static_label = match (name, lang) {
            ("base" | "b", UiLang::En) => Some("Base"),
            ("base" | "b", UiLang::Es) => Some("Base"),
            ("square_bottom_left" | "bl", UiLang::En) => Some("Bottom Left Canton"),
            ("square_bottom_left" | "bl", UiLang::Es) => Some("Cantón inferior izquierdo"),
            ("square_bottom_right" | "br", UiLang::En) => Some("Bottom Right Canton"),
            ("square_bottom_right" | "br", UiLang::Es) => Some("Cantón inferior derecho"),
            ("square_top_left" | "tl", UiLang::En) => Some("Top Left Canton"),
            ("square_top_left" | "tl", UiLang::Es) => Some("Cantón superior izquierdo"),
            ("square_top_right" | "tr", UiLang::En) => Some("Top Right Canton"),
            ("square_top_right" | "tr", UiLang::Es) => Some("Cantón superior derecho"),
            ("stripe_bottom" | "bs", UiLang::En) => Some("Bottom Stripe"),
            ("stripe_bottom" | "bs", UiLang::Es) => Some("Franja inferior"),
            ("stripe_top" | "ts", UiLang::En) => Some("Top Stripe"),
            ("stripe_top" | "ts", UiLang::Es) => Some("Franja superior"),
            ("stripe_left" | "ls", UiLang::En) => Some("Left Stripe"),
            ("stripe_left" | "ls", UiLang::Es) => Some("Franja izquierda"),
            ("stripe_right" | "rs", UiLang::En) => Some("Right Stripe"),
            ("stripe_right" | "rs", UiLang::Es) => Some("Franja derecha"),
            ("stripe_center" | "cs", UiLang::En) => Some("Center Stripe"),
            ("stripe_center" | "cs", UiLang::Es) => Some("Franja vertical central"),
            ("stripe_middle" | "ms", UiLang::En) => Some("Middle Stripe"),
            ("stripe_middle" | "ms", UiLang::Es) => Some("Franja horizontal central"),
            ("stripe_downright" | "drs", UiLang::En) => Some("Down Right Stripe"),
            ("stripe_downright" | "drs", UiLang::Es) => Some("Banda diagonal"),
            ("stripe_downleft" | "dls", UiLang::En) => Some("Down Left Stripe"),
            ("stripe_downleft" | "dls", UiLang::Es) => Some("Barra diagonal"),
            ("small_stripes" | "ss", UiLang::En) => Some("Small Stripes"),
            ("small_stripes" | "ss", UiLang::Es) => Some("Franjas verticales"),
            ("cross" | "cr", UiLang::En) => Some("Cross (Saltire)"),
            ("cross" | "cr", UiLang::Es) => Some("Aspa"),
            ("straight_cross" | "sc", UiLang::En) => Some("Cross"),
            ("straight_cross" | "sc", UiLang::Es) => Some("Cruz"),
            ("triangle_bottom" | "bt", UiLang::En) => Some("Bottom Chevron"),
            ("triangle_bottom" | "bt", UiLang::Es) => Some("Chevrón inferior"),
            ("triangle_top" | "tt", UiLang::En) => Some("Top Chevron"),
            ("triangle_top" | "tt", UiLang::Es) => Some("Chevrón superior"),
            ("triangles_bottom" | "bts", UiLang::En) => Some("Bottom Indented"),
            ("triangles_bottom" | "bts", UiLang::Es) => Some("Dentado inferior"),
            ("triangles_top" | "tts", UiLang::En) => Some("Top Indented"),
            ("triangles_top" | "tts", UiLang::Es) => Some("Dentado superior"),
            ("diagonal_left" | "ld", UiLang::En) => Some("Left Diagonal"),
            ("diagonal_left" | "ld", UiLang::Es) => Some("Mitad diagonal izquierda"),
            ("diagonal_up_right" | "rd", UiLang::En) => Some("Right Diagonal"),
            ("diagonal_up_right" | "rd", UiLang::Es) => Some("Mitad diagonal derecha"),
            ("diagonal_up_left" | "lud", UiLang::En) => Some("Up Left Diagonal"),
            ("diagonal_up_left" | "lud", UiLang::Es) => Some("Diagonal superior izquierda"),
            ("diagonal_right" | "rud", UiLang::En) => Some("Up Right Diagonal"),
            ("diagonal_right" | "rud", UiLang::Es) => Some("Diagonal superior derecha"),
            ("circle" | "mc", UiLang::En) => Some("Roundel"),
            ("circle" | "mc", UiLang::Es) => Some("Círculo"),
            ("rhombus" | "mr", UiLang::En) => Some("Lozenge"),
            ("rhombus" | "mr", UiLang::Es) => Some("Rombo"),
            ("half_vertical" | "vh", UiLang::En) => Some("Left Half"),
            ("half_vertical" | "vh", UiLang::Es) => Some("Mitad izquierda"),
            ("half_horizontal" | "hh", UiLang::En) => Some("Top Half"),
            ("half_horizontal" | "hh", UiLang::Es) => Some("Mitad superior"),
            ("half_vertical_right" | "vhr", UiLang::En) => Some("Right Half"),
            ("half_vertical_right" | "vhr", UiLang::Es) => Some("Mitad derecha"),
            ("half_horizontal_bottom" | "hhb", UiLang::En) => Some("Bottom Half"),
            ("half_horizontal_bottom" | "hhb", UiLang::Es) => Some("Mitad inferior"),
            ("border" | "bo", UiLang::En) => Some("Bordure"),
            ("border" | "bo", UiLang::Es) => Some("Borde"),
            ("curly_border" | "cbo", UiLang::En) => Some("Bordure Indented"),
            ("curly_border" | "cbo", UiLang::Es) => Some("Borde dentado"),
            ("gradient" | "gra", UiLang::En) => Some("Gradient"),
            ("gradient" | "gra", UiLang::Es) => Some("Degradado superior"),
            ("gradient_up" | "gru", UiLang::En) => Some("Base Gradient"),
            ("gradient_up" | "gru", UiLang::Es) => Some("Degradado inferior"),
            ("bricks" | "bri", UiLang::En) => Some("Field Masoned"),
            ("bricks" | "bri", UiLang::Es) => Some("Ladrillos"),
            ("globe" | "glb", UiLang::En) => Some("Globe"),
            ("globe" | "glb", UiLang::Es) => Some("Globo"),
            ("creeper" | "cre", UiLang::En) => Some("Creeper Charge"),
            ("creeper" | "cre", UiLang::Es) => Some("Estampado de creeper"),
            ("skull" | "sku", UiLang::En) => Some("Skull Charge"),
            ("skull" | "sku", UiLang::Es) => Some("Estampado de calavera"),
            ("flower" | "flo", UiLang::En) => Some("Flower Charge"),
            ("flower" | "flo", UiLang::Es) => Some("Estampado de flor"),
            ("mojang" | "moj", UiLang::En) => Some("Thing"),
            ("mojang" | "moj", UiLang::Es) => Some("Cosa"),
            _ => None,
        };
        if let Some(label) = static_label {
            return label.to_string();
        }
        humanize_snake_case(name, lang)
    }

    pub fn state_chips(&self, full_id: &str, lang: UiLang) -> Vec<StateChip> {
        let props = blockstate::properties(full_id);
        let mut chips = Vec::new();
        for (key, value) in props {
            if is_trivial_false_default(&key, &value) {
                continue;
            }
            let label = localize_property(&key, &value, lang);
            chips.push(StateChip { key, value, label });
        }
        chips
    }

    pub fn matches_query(&self, full_id: &str, query: &str, lang: UiLang) -> bool {
        let norm_query = normalize_search(query);
        let tokens: Vec<&str> = norm_query.split_whitespace().collect();
        if tokens.is_empty() {
            return true;
        }
        let base = blockstate::base_id(full_id);
        let short = base.strip_prefix("minecraft:").unwrap_or(base);
        let candidates = [
            normalize_search(full_id),
            normalize_search(short),
            normalize_search(&self.display_block(full_id, lang)),
            normalize_search(&self.display_block(full_id, lang.other())),
        ];
        tokens
            .iter()
            .all(|tok| candidates.iter().any(|cand| cand.contains(tok)))
    }
}

fn load_archive_lang(path: &Path, names: &mut BlockNames) -> Result<()> {
    let mut zip = open_zip(path)?;
    if let Some(map) = read_lang_json(&mut zip, LANG_EN_US) {
        names.en.extend(map);
    }
    if let Some(map) = read_lang_json(&mut zip, LANG_ES_MX) {
        names.es.extend(map);
    }
    if let Some(map) = read_lang_json(&mut zip, LANG_ES_ES) {
        names.es.extend(map);
    }
    Ok(())
}

fn read_lang_json(
    zip: &mut zip::ZipArchive<std::fs::File>,
    entry_name: &str,
) -> Option<HashMap<String, String>> {
    let mut file = zip.by_name(entry_name).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&buf).ok()?;
    let obj = value.as_object()?;
    let mut out = HashMap::with_capacity(obj.len());
    for (k, v) in obj {
        if let Some(s) = v.as_str() {
            out.insert(k.clone(), s.to_string());
        }
    }
    Some(out)
}

fn is_trivial_false_default(key: &str, value: &str) -> bool {
    value == "false"
        && matches!(
            key,
            "waterlogged"
                | "powered"
                | "lit"
                | "open"
                | "occupied"
                | "hanging"
                | "persistent"
                | "snowy"
                | "triggered"
                | "inverted"
                | "locked"
                | "extended"
                | "attached"
                | "disarmed"
                | "has_record"
                | "has_book"
                | "in_wall"
                | "signal_fire"
                | "unstable"
                | "conditional"
                | "drag"
                | "cracked"
                | "bloom"
                | "can_summon"
                | "shrieking"
        )
}

fn localize_property(key: &str, value: &str, lang: UiLang) -> String {
    match (key, value, lang) {
        ("facing", "north", UiLang::En) => "North".into(),
        ("facing", "north", UiLang::Es) => "Norte".into(),
        ("facing", "south", UiLang::En) => "South".into(),
        ("facing", "south", UiLang::Es) => "Sur".into(),
        ("facing", "east", UiLang::En) => "East".into(),
        ("facing", "east", UiLang::Es) => "Este".into(),
        ("facing", "west", UiLang::En) => "West".into(),
        ("facing", "west", UiLang::Es) => "Oeste".into(),
        ("facing", "up", UiLang::En) => "Up".into(),
        ("facing", "up", UiLang::Es) => "Arriba".into(),
        ("facing", "down", UiLang::En) => "Down".into(),
        ("facing", "down", UiLang::Es) => "Abajo".into(),

        ("half", "top" | "upper", UiLang::En) => "Top".into(),
        ("half", "top" | "upper", UiLang::Es) => "Superior".into(),
        ("half", "bottom" | "lower", UiLang::En) => "Bottom".into(),
        ("half", "bottom" | "lower", UiLang::Es) => "Inferior".into(),

        ("type", "top", UiLang::En) => "Top".into(),
        ("type", "top", UiLang::Es) => "Superior".into(),
        ("type", "bottom", UiLang::En) => "Bottom".into(),
        ("type", "bottom", UiLang::Es) => "Inferior".into(),
        ("type", "double", UiLang::En) => "Double".into(),
        ("type", "double", UiLang::Es) => "Doble".into(),
        ("type", "single", UiLang::En) => "Single".into(),
        ("type", "single", UiLang::Es) => "Simple".into(),
        ("type", "left", UiLang::En) => "Left".into(),
        ("type", "left", UiLang::Es) => "Izquierda".into(),
        ("type", "right", UiLang::En) => "Right".into(),
        ("type", "right", UiLang::Es) => "Derecha".into(),

        ("axis", "x", _) => "X".into(),
        ("axis", "y", _) => "Y".into(),
        ("axis", "z", _) => "Z".into(),

        ("waterlogged", "true", UiLang::En) => "Waterlogged".into(),
        ("waterlogged", "true", UiLang::Es) => "Acuoso".into(),
        ("powered", "true", UiLang::En) => "Powered".into(),
        ("powered", "true", UiLang::Es) => "Activado".into(),
        ("lit", "true", UiLang::En) => "Lit".into(),
        ("lit", "true", UiLang::Es) => "Encendido".into(),
        ("open", "true", UiLang::En) => "Open".into(),
        ("open", "true", UiLang::Es) => "Abierto".into(),

        ("shape", "straight", UiLang::En) => "Straight".into(),
        ("shape", "straight", UiLang::Es) => "Recto".into(),
        ("shape", "inner_left", UiLang::En) => "Inner Left".into(),
        ("shape", "inner_left", UiLang::Es) => "Interior izq.".into(),
        ("shape", "inner_right", UiLang::En) => "Inner Right".into(),
        ("shape", "inner_right", UiLang::Es) => "Interior der.".into(),
        ("shape", "outer_left", UiLang::En) => "Outer Left".into(),
        ("shape", "outer_left", UiLang::Es) => "Exterior izq.".into(),
        ("shape", "outer_right", UiLang::En) => "Outer Right".into(),
        ("shape", "outer_right", UiLang::Es) => "Exterior der.".into(),

        _ => format!("{key}={value}"),
    }
}

fn humanize_snake_case(snake: &str, lang: UiLang) -> String {
    snake
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| match lang {
            UiLang::En => title_case_word(w),
            UiLang::Es => translate_es_root(w).unwrap_or_else(|| title_case_word(w)),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_case_word(w: &str) -> String {
    let mut chars = w.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out = String::with_capacity(w.len());
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
            out
        }
    }
}

fn translate_es_root(word: &str) -> Option<String> {
    let es = match word {
        "stone" => "Piedra",
        "cobblestone" => "Adoquín",
        "blackstone" => "Piedra negra",
        "deepslate" => "Pizarra profunda",
        "bricks" => "Ladrillos",
        "brick" => "Ladrillo",
        "polished" => "Pulida",
        "smooth" => "Lisa",
        "cut" => "Cortado",
        "chiseled" => "Cincelada",
        "cracked" => "Agrietada",
        "mossy" => "Musgosa",
        "oak" => "Roble",
        "spruce" => "Abeto",
        "birch" => "Abedul",
        "jungle" => "Jungla",
        "acacia" => "Acacia",
        "dark" => "Oscuro",
        "mangrove" => "Mangle",
        "cherry" => "Cerezo",
        "bamboo" => "Bambú",
        "crimson" => "Carmesí",
        "warped" => "Distorsionado",
        "planks" => "Tablones",
        "log" => "Tronco",
        "wood" => "Madera",
        "stairs" => "Escaleras",
        "slab" => "Losa",
        "wall" => "Muro",
        "fence" => "Valla",
        "gate" => "Puerta de valla",
        "door" => "Puerta",
        "trapdoor" => "Trampilla",
        "glass" => "Cristal",
        "pane" => "Panel",
        "wool" => "Lana",
        "concrete" => "Hormigón",
        "terracotta" => "Terracota",
        "copper" => "Cobre",
        "waxed" => "Encerado",
        "exposed" => "Expuesto",
        "weathered" => "Desgastado",
        "oxidized" => "Oxidado",
        "iron" => "Hierro",
        "gold" => "Oro",
        "diamond" => "Diamante",
        "emerald" => "Esmeralda",
        "sand" => "Arena",
        "sandstone" => "Arenisca",
        "dirt" => "Tierra",
        "grass" => "Césped",
        "leaves" => "Hojas",
        "water" => "Agua",
        "lava" => "Lava",
        _ => return None,
    };
    Some(es.to_string())
}

/// Lowercases and folds Latin accents/diacritics (`á→a`, `ñ→n`, etc.) for
/// accent-insensitive bilingual search.
fn normalize_search(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.trim().chars() {
        for lower in ch.to_lowercase() {
            out.push(fold_accent(lower));
        }
    }
    out
}

fn fold_accent(ch: char) -> char {
    match ch {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ý' | 'ÿ' => 'y',
        _ => ch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn write_lang_zip(path: &std::path::Path, entries: &[(&str, &str)]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        for (name, body) in entries {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn reads_en_and_es_names_from_fake_jar_and_pack_override() {
        let dir = TempDir::new().unwrap();
        let jar = dir.path().join("client.jar");
        let pack = dir.path().join("pack.zip");

        write_lang_zip(
            &jar,
            &[
                (
                    "assets/minecraft/lang/en_us.json",
                    r#"{"block.minecraft.stone_bricks":"Stone Bricks","block.minecraft.oak_planks":"Oak Planks"}"#,
                ),
                (
                    "assets/minecraft/lang/es_es.json",
                    r#"{"block.minecraft.stone_bricks":"Ladrillos de piedra","block.minecraft.oak_planks":"Tablones de roble"}"#,
                ),
            ],
        );
        write_lang_zip(
            &pack,
            &[(
                "assets/minecraft/lang/es_es.json",
                r#"{"block.minecraft.stone_bricks":"Ladrillos de piedra tallada"}"#,
            )],
        );

        let names = BlockNames::from_archives(&[jar], &[pack]).unwrap();
        assert_eq!(
            names.display_block("minecraft:stone_bricks", UiLang::En),
            "Stone Bricks"
        );
        assert_eq!(
            names.display_block("minecraft:stone_bricks", UiLang::Es),
            "Ladrillos de piedra tallada"
        );
        assert_eq!(
            names.display_block("minecraft:oak_planks", UiLang::Es),
            "Tablones de roble"
        );
    }

    #[test]
    fn fallback_humanizes_snake_case_without_jar() {
        let names = BlockNames::empty();
        assert_eq!(
            names.display_block("minecraft:polished_blackstone_bricks", UiLang::En),
            "Polished Blackstone Bricks"
        );
        assert_eq!(
            names.display_block("waxed_weathered_cut_copper_stairs[facing=east]", UiLang::En),
            "Waxed Weathered Cut Copper Stairs"
        );
    }

    #[test]
    fn parses_state_chips_and_hides_false_defaults() {
        let names = BlockNames::empty();
        let chips = names.state_chips(
            "minecraft:oak_stairs[facing=north,half=top,waterlogged=false]",
            UiLang::Es,
        );
        let labels: Vec<&str> = chips.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["Norte", "Superior"]);
    }

    #[test]
    fn bilingual_accent_insensitive_search() {
        let dir = TempDir::new().unwrap();
        let jar = dir.path().join("client.jar");
        write_lang_zip(
            &jar,
            &[
                (
                    "assets/minecraft/lang/en_us.json",
                    r#"{"block.minecraft.cut_copper_stairs":"Cut Copper Stairs"}"#,
                ),
                (
                    "assets/minecraft/lang/es_es.json",
                    r#"{"block.minecraft.cut_copper_stairs":"Escaleras de cobre cortado"}"#,
                ),
            ],
        );

        let names = BlockNames::from_archives(&[jar], &[]).unwrap();
        assert!(names.matches_query("minecraft:cut_copper_stairs", "escalera cobre", UiLang::Es));
        assert!(names.matches_query("minecraft:cut_copper_stairs", "cut_copper", UiLang::Es));
        assert!(!names.matches_query("minecraft:cut_copper_stairs", "granito", UiLang::Es));
    }
}

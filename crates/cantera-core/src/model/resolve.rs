use super::json::{self, Choices, Condition};
use crate::assets::Layers;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelRef {
    pub model: String,
    pub x: u16,
    pub y: u16,
    pub uvlock: bool,
}
#[derive(Debug, PartialEq)]
pub(crate) struct ResolvedModel {
    pub elements: Vec<json::Element>,
    pub textures: HashMap<String, String>,
    pub ambient_occlusion: bool,
    pub builtin: Option<String>,
    pub render_type: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ModelError {
    Missing(String),
    Cycle(String),
    TooDeep(String),
}

fn choose(choices: &Choices, seed: u64) -> Option<ModelRef> {
    let choices = match choices {
        Choices::One(c) => std::slice::from_ref(c),
        Choices::Many(c) => c.as_slice(),
    };
    let total: u64 = choices.iter().map(|c| u64::from(c.weight)).sum();
    if total == 0 {
        return None;
    }
    let mut n = seed % total;
    for c in choices {
        if n < u64::from(c.weight) {
            return Some(ModelRef {
                model: c.model.clone(),
                x: c.x,
                y: c.y,
                uvlock: c.uvlock,
            });
        }
        n -= u64::from(c.weight);
    }
    None
}
fn matches(condition: &Condition, props: &BTreeMap<String, String>) -> bool {
    match condition {
        Condition::Or { or } => or.iter().any(|c| matches(c, props)),
        Condition::And { and } => and.iter().all(|c| matches(c, props)),
        Condition::Properties(p) => p.iter().all(|(key, values)| {
            props
                .get(key)
                .is_some_and(|v| values.split('|').any(|x| x == v))
        }),
    }
}
pub(crate) fn select(
    state: &json::BlockState,
    props: &BTreeMap<String, String>,
    seed: u64,
) -> Vec<ModelRef> {
    let mut result = Vec::new();
    if let Some((_, choices)) = state.variants.iter().find(|(key, _)| {
        key.is_empty()
            || key.split(',').all(|pair| {
                pair.split_once('=')
                    .is_some_and(|(k, v)| props.get(k).is_some_and(|p| p == v))
            })
    }) {
        result.extend(choose(choices, seed));
    }
    for part in &state.multipart {
        if part.when.as_ref().is_none_or(|c| matches(c, props)) {
            result.extend(choose(&part.apply, seed));
        }
    }
    result
}
fn identifier(name: &str) -> (&str, &str) {
    name.split_once(':').unwrap_or(("minecraft", name))
}
pub(crate) fn resolve(layers: &mut Layers, model: &str) -> Result<ResolvedModel, ModelError> {
    let mut current = model.to_string();
    let mut seen = HashSet::new();
    let mut textures = HashMap::new();
    let mut elements = None;
    let mut ambient = None;
    let mut builtin = None;
    let mut render_type = None;
    loop {
        let (namespace, path) = identifier(&current);
        let canonical = format!("{namespace}:{path}");
        if path.starts_with("builtin/") {
            builtin = Some(path.to_string());
            break;
        }
        if !seen.insert(canonical.clone()) {
            return Err(ModelError::Cycle(canonical));
        }
        if seen.len() > 16 {
            return Err(ModelError::TooDeep(canonical));
        }
        let file = format!("assets/{namespace}/models/{path}.json");
        let data = layers
            .read(&file)
            .ok_or_else(|| ModelError::Missing(canonical.clone()))?;
        let parsed: json::Model =
            serde_json::from_slice(&data).map_err(|_| ModelError::Missing(canonical))?;
        for (key, value) in parsed.textures {
            textures.entry(key).or_insert(value);
        }
        if elements.is_none() {
            elements = parsed.elements;
        }
        if ambient.is_none() {
            ambient = parsed.ambientocclusion;
        }
        if render_type.is_none() {
            render_type = parsed.render_type;
        }
        match parsed.parent {
            Some(parent) => current = parent,
            None => break,
        }
    }
    Ok(ResolvedModel {
        elements: elements.unwrap_or_default(),
        textures,
        ambient_occlusion: ambient.unwrap_or(true),
        builtin,
        render_type,
    })
}
pub(crate) fn texture_path(textures: &HashMap<String, String>, reference: &str) -> Option<String> {
    // Vanilla client models commonly use a bare texture variable (for
    // example `"texture": "all"`) as well as the documented `#all` form.
    let mut value = if reference.starts_with('#') || textures.contains_key(reference) {
        reference
    } else {
        return Some(
            reference
                .strip_prefix("minecraft:")
                .unwrap_or(reference)
                .to_string(),
        );
    };
    if !value.starts_with('#') {
        value = textures.get(value)?;
    }
    let mut seen = HashSet::new();
    while let Some(key) = value.strip_prefix('#') {
        if !seen.insert(key) {
            return None;
        }
        value = textures.get(key)?;
    }
    Some(
        value
            .strip_prefix("minecraft:")
            .unwrap_or(value)
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::json;
    use super::{resolve, select, texture_path, ModelError};
    use crate::assets::{open_zip, Layers};
    use std::collections::BTreeMap;
    use std::io::Write;

    fn props(items: &[(&str, &str)]) -> BTreeMap<String, String> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    fn state(s: &str) -> json::BlockState {
        serde_json::from_str(s).unwrap()
    }
    fn layers(models: &[(&str, &str)]) -> (tempfile::TempDir, Layers) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, data) in models {
            zip.start_file(
                format!("assets/minecraft/models/{name}.json"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        (dir, Layers(vec![open_zip(&path).unwrap()]))
    }
    #[test]
    fn variant_matches_partial_keys() {
        let s = state(r#"{"variants":{"facing=east,half=bottom":{"model":"block/east"}}}"#);
        assert_eq!(
            select(
                &s,
                &props(&[
                    ("facing", "east"),
                    ("half", "bottom"),
                    ("shape", "straight"),
                    ("waterlogged", "false")
                ]),
                0
            )[0]
            .model,
            "block/east"
        );
    }
    #[test]
    fn weighted_variant_is_deterministic() {
        let s = state(r#"{"variants":{"": [{"model":"a","weight":1},{"model":"b","weight":3}]}}"#);
        assert_eq!(select(&s, &props(&[]), 42), select(&s, &props(&[]), 42));
        let count = (0..1000)
            .filter(|seed| select(&s, &props(&[]), *seed)[0].model == "a")
            .count();
        assert!((200..=300).contains(&count));
    }
    #[test]
    fn multipart_or_and_pipe() {
        let s = state(
            r#"{"multipart":[{"when":{"OR":[{"north":"low|tall"},{"up":"true"}]},"apply":{"model":"or"}},{"when":{"AND":[{"north":"tall"},{"up":"true"}]},"apply":{"model":"and"}}]}"#,
        );
        assert_eq!(
            select(&s, &props(&[("north", "tall"), ("up", "false")]), 0).len(),
            1
        );
        assert_eq!(
            select(&s, &props(&[("north", "none"), ("up", "true")]), 0).len(),
            1
        );
        assert_eq!(
            select(&s, &props(&[("north", "none"), ("up", "false")]), 0).len(),
            0
        );
        assert_eq!(
            select(&s, &props(&[("north", "tall"), ("up", "true")]), 0).len(),
            2
        );
    }
    #[test]
    fn parent_chain_merges_textures() {
        let (_dir, mut l) = layers(&[
            (
                "block/child",
                r##"{"parent":"block/base","textures":{"all":"block/x"}}"##,
            ),
            (
                "block/base",
                r##"{"textures":{"side":"#all"},"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{"north":{"texture":"#side"}}}]}"##,
            ),
        ]);
        let m = resolve(&mut l, "block/child").unwrap();
        assert_eq!(m.elements.len(), 1);
        assert_eq!(
            texture_path(&m.textures, "#side").as_deref(),
            Some("block/x")
        );
    }
    #[test]
    fn parent_cycle_is_error() {
        let (_dir, mut l) = layers(&[
            ("a", r#"{"parent":"b"}"#),
            ("b", r#"{"parent":"minecraft:a"}"#),
        ]);
        assert!(matches!(resolve(&mut l, "a"), Err(ModelError::Cycle(_))));
    }
    #[test]
    fn chain_over_16_is_too_deep() {
        let names: Vec<String> = (0..17).map(|i| format!("m{i}")).collect();
        let contents: Vec<String> = (0..17)
            .map(|i| {
                if i < 16 {
                    format!(r#"{{"parent":"m{}"}}"#, i + 1)
                } else {
                    "{}".into()
                }
            })
            .collect();
        let refs: Vec<(&str, &str)> = names
            .iter()
            .zip(&contents)
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let (_dir, mut l) = layers(&refs);
        assert!(matches!(resolve(&mut l, "m0"), Err(ModelError::TooDeep(_))));
    }
    #[test]
    fn missing_model_is_error() {
        let (_dir, mut l) = layers(&[]);
        assert!(matches!(
            resolve(&mut l, "absent"),
            Err(ModelError::Missing(_))
        ));
    }
    #[test]
    fn builtin_entity_is_reported() {
        let (_dir, mut l) = layers(&[("chest", r#"{"parent":"builtin/entity"}"#)]);
        assert_eq!(
            resolve(&mut l, "chest").unwrap().builtin.as_deref(),
            Some("builtin/entity")
        );
    }
    #[test]
    fn namespaced_model_strips_minecraft() {
        let (_dir, mut l) = layers(&[("block/stone", "{}")]);
        assert_eq!(
            resolve(&mut l, "minecraft:block/stone").unwrap(),
            resolve(&mut l, "block/stone").unwrap()
        );
    }

    #[test]
    fn child_elements_and_ambient_override_parent() {
        let (_dir, mut l) = layers(&[
            (
                "child",
                r#"{"parent":"base","elements":[],"ambientocclusion":false}"#,
            ),
            (
                "base",
                r##"{"ambientocclusion":true,"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{"up":{"texture":"#all"}}}]}"##,
            ),
        ]);
        let m = resolve(&mut l, "child").unwrap();
        assert!(m.elements.is_empty());
        assert!(!m.ambient_occlusion);
    }
    #[test]
    fn cyclic_and_missing_texture_aliases_return_none() {
        let textures = [
            ("a".to_owned(), "#b".to_owned()),
            ("b".to_owned(), "#a".to_owned()),
        ]
        .into_iter()
        .collect();
        assert_eq!(texture_path(&textures, "#a"), None);
        assert_eq!(texture_path(&textures, "#missing"), None);
    }
    #[test]
    fn resource_pack_model_takes_priority() {
        let (_base_dir, mut base) = layers(&[("test", r#"{"textures":{"all":"block/base"}}"#)]);
        let (_pack_dir, mut pack) = layers(&[("test", r#"{"textures":{"all":"block/pack"}}"#)]);
        pack.0.append(&mut base.0);
        let model = resolve(&mut pack, "test").unwrap();
        assert_eq!(
            texture_path(&model.textures, "#all").as_deref(),
            Some("block/pack")
        );
    }
}

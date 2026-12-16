//! JSON types used by the model resolver and baker.
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Deserialize)]
pub(crate) struct BlockState {
    #[serde(default)]
    pub variants: BTreeMap<String, Choices>,
    #[serde(default)]
    pub multipart: Vec<Part>,
}
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Choices {
    One(Choice),
    Many(Vec<Choice>),
}
#[derive(Debug, Deserialize)]
pub(crate) struct Choice {
    pub model: String,
    #[serde(default)]
    pub x: u16,
    #[serde(default)]
    pub y: u16,
    #[serde(default)]
    pub uvlock: bool,
    #[serde(default = "one")]
    pub weight: u32,
}
fn one() -> u32 {
    1
}
#[derive(Debug, Deserialize)]
pub(crate) struct Part {
    pub when: Option<Condition>,
    pub apply: Choices,
}
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Condition {
    Or {
        #[serde(rename = "OR")]
        or: Vec<Condition>,
    },
    And {
        #[serde(rename = "AND")]
        and: Vec<Condition>,
    },
    Properties(BTreeMap<String, String>),
}
#[derive(Debug, Deserialize)]
pub(crate) struct Model {
    pub parent: Option<String>,
    #[serde(default)]
    pub textures: HashMap<String, String>,
    pub elements: Option<Vec<Element>>,
    pub ambientocclusion: Option<bool>,
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Element {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub rotation: Option<Rotation>,
    #[serde(default = "yes")]
    pub shade: bool,
    pub faces: HashMap<String, ElementFace>,
}
fn yes() -> bool {
    true
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Rotation {
    pub origin: [f32; 3],
    pub axis: String,
    pub angle: f32,
    #[serde(default)]
    pub rescale: bool,
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct ElementFace {
    pub uv: Option<[f32; 4]>,
    pub texture: String,
    #[serde(default)]
    pub rotation: u16,
    pub cullface: Option<String>,
    pub tintindex: Option<u8>,
}

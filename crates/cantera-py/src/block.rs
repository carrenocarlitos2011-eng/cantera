//! `Block`, and the discovery helpers an agent uses to find valid names.

use crate::errors::{describe, from_core, BlockError};
use cantera_core::blockstate::{base_id, join, properties};
use cantera_core::catalog::{self, BlockSource, Family};
use cantera_world::BlockId;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyString};
use std::collections::BTreeMap;

/// A Minecraft block state such as `oak_stairs[facing=north,half=bottom]`.
///
/// Anywhere a block is expected you can pass a plain string
/// (`"stone"`, `"minecraft:oak_stairs[facing=east]"`) and it is checked the
/// same way. A name that does not exist raises `BlockError` with the
/// closest valid name.
#[pyclass(frozen, eq, hash, name = "Block", module = "cantera")]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyBlock(pub BlockId);

#[pymethods]
impl PyBlock {
    /// `Block("oak_stairs", facing="north", half="bottom")`. Booleans and
    /// numbers are turned into the text Minecraft uses (`waterlogged=True`
    /// becomes `waterlogged=true`).
    #[new]
    #[pyo3(signature = (name, **props))]
    fn new(name: &str, props: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let mut full = name.trim().to_string();
        if let Some(props) = props.filter(|p| !p.is_empty()) {
            let mut merged = properties(&full.to_lowercase());
            for (key, value) in props {
                merged.insert(key.extract::<String>()?, state_value(&value)?);
            }
            full = join(base_id(&full.to_lowercase()), &merged);
        }
        parse(&full, "Block").map(PyBlock)
    }

    /// The full name: `minecraft:oak_stairs[facing=north,half=bottom]`.
    #[getter]
    fn name(&self) -> String {
        self.0.name().to_string()
    }

    /// The block without its state: `minecraft:oak_stairs`.
    #[getter]
    fn id(&self) -> String {
        let name = self.0.name();
        base_id(&name).to_string()
    }

    /// The state values this block has, as a dict.
    #[getter]
    fn properties(&self) -> BTreeMap<String, String> {
        properties(&self.0.name())
    }

    /// `True` for air, cave air and void air.
    #[getter]
    fn is_air(&self) -> bool {
        self.0.is_air()
    }

    /// The same block with some state values changed:
    /// `stairs.with_state(facing="south")`.
    #[pyo3(signature = (**props))]
    fn with_state(&self, props: Option<&Bound<'_, PyDict>>) -> PyResult<PyBlock> {
        let name = self.0.name();
        let mut merged = properties(&name);
        for (key, value) in props.into_iter().flatten() {
            merged.insert(key.extract::<String>()?, state_value(&value)?);
        }
        parse(&join(base_id(&name), &merged), "Block.with_state").map(PyBlock)
    }

    fn __str__(&self) -> String {
        self.0.name().to_string()
    }

    fn __repr__(&self) -> String {
        format!("Block('{}')", self.0.name())
    }
}

fn state_value(v: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(b) = v.cast::<PyBool>() {
        return Ok(b.is_true().to_string());
    }
    if let Ok(s) = v.cast::<PyString>() {
        return Ok(s.to_string());
    }
    if let Ok(n) = v.extract::<i64>() {
        return Ok(n.to_string());
    }
    Err(PyTypeError::new_err(format!(
        "block state values must be str, bool or int, got {}",
        describe(v)
    )))
}

fn parse(name: &str, call: &str) -> PyResult<BlockId> {
    BlockId::parse(name).map_err(|e| from_core(call, e))
}

/// A block from a `Block` or a string; `what` names the argument.
pub fn to_block(obj: &Bound<'_, PyAny>, call: &str) -> PyResult<BlockId> {
    if let Ok(b) = obj.cast::<PyBlock>() {
        return Ok(b.get().0);
    }
    if let Ok(s) = obj.cast::<PyString>() {
        return parse(&s.to_string(), call);
    }
    Err(PyTypeError::new_err(format!(
        "{call}: expected a block name (str) or a Block, got {}",
        describe(obj)
    )))
}

/// Block names containing `query`, best matches first.
///
/// Searching `"stair"` finds `minecraft:oak_stairs`, `minecraft:stone_stairs`
/// and so on; use it to find the exact name of a block.
#[pyfunction]
#[pyo3(signature = (query, limit=40, family=None))]
pub fn find_blocks(query: &str, limit: usize, family: Option<&str>) -> PyResult<Vec<String>> {
    let filter = match family.map(str::to_ascii_lowercase).as_deref() {
        None => None,
        Some("stone") => Some(Family::Stone),
        Some("wood") => Some(Family::Wood),
        Some("plants") => Some(Family::Plants),
        Some("redstone") => Some(Family::Redstone),
        Some("decoration") => Some(Family::Decoration),
        Some("entities") => Some(Family::Entities),
        Some("fluids") => Some(Family::Fluids),
        Some("colored") => Some(Family::Colored),
        Some("other") => Some(Family::Other),
        Some(value) => {
            return Err(PyTypeError::new_err(format!(
                "unknown block family {value:?}"
            )))
        }
    };
    let catalog = cantera_core::active_catalog();
    Ok(catalog::search(&catalog, query, filter, limit)
        .into_iter()
        .map(|b| b.info.id.clone())
        .collect())
}

/// What a block is: when it was added and the values of each state
/// property, e.g. `{"facing": ["east", "north", ...], "half": [...]}`.
#[pyfunction]
pub fn block_info(py: Python<'_>, name: &str) -> PyResult<Py<PyDict>> {
    let catalog = cantera_core::active_catalog();
    let raw = base_id(name.trim());
    let requested = if raw.contains(':') {
        raw.to_string()
    } else {
        format!("minecraft:{raw}")
    };
    let info = catalog.get(&requested).ok_or_else(|| {
        let suggestions = catalog::suggest(&catalog, &requested, 5).join(", ");
        BlockError::new_err(format!("block_info: {requested} is not in the active block catalog; did you mean: {suggestions}"))
    })?;
    parse(name.trim(), "block_info")?;
    let out = PyDict::new(py);
    out.set_item("id", &info.info.id)?;
    out.set_item("added", &info.info.added)?;
    out.set_item("properties", &info.info.properties)?;
    let source = match info.source {
        BlockSource::Bundled => "bundled",
        BlockSource::Jar | BlockSource::Both => "client",
    };
    out.set_item("source", source)?;
    out.set_item(
        "family",
        format!("{:?}", catalog::family(&info.info.id)).to_ascii_lowercase(),
    )?;
    let default_props: BTreeMap<_, _> = info
        .info
        .properties
        .iter()
        .filter_map(|(k, values)| values.first().map(|v| (k.clone(), v.clone())))
        .collect();
    out.set_item("default_state", join(&info.info.id, &default_props))?;
    Ok(out.unbind())
}

#[pyfunction]
/// Names of the block families in the active catalog.
pub fn families() -> Vec<String> {
    [
        "stone",
        "wood",
        "plants",
        "redstone",
        "decoration",
        "entities",
        "fluids",
        "colored",
        "other",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

/// The Minecraft versions cantera can write for, oldest first.
#[pyfunction]
pub fn versions() -> Vec<String> {
    cantera_core::version::VERSIONS
        .iter()
        .map(|v| v.name.to_string())
        .collect()
}

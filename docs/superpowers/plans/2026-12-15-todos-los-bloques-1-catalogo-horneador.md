# Todos los bloques — Sub-plan 1: catálogo + horneador de modelos + render

> **Para quien ejecute:** cada tarea la implementa **Codex CLI** con el modelo
> indicado (`codex exec -m gpt-6-luna …` o `codex exec -m gpt-6.1-terra …`,
> siempre con `-m` explícito, desde la raíz del repo, con este plan y el spec
> en el prompt). **No hay agentes revisores:** la garantía son las pruebas de
> cada tarea. Claude revisa el diff por encima, corre las pruebas y hace un
> commit por tarea en `main`. Se para cada 3 tareas para que ian revise.
> Los pasos usan casillas (`- [ ]`).

**Objetivo:** que cantera conozca en tiempo de ejecución cualquier bloque del
`.jar` del usuario y lo dibuje con la geometría real de su modelo JSON en el
visor de la GUI y en `cantera-render`.

**Arquitectura:** `BlockCatalog` (cantera-core) une las tablas incluidas con los
`.jar`/paquetes. Un horneador (`cantera-core/src/model/`) convierte cada estado
de bloque en `BakedModel` (quads libres + qué caras tapa), cacheado por estado.
La GUI y `cantera-render` mantienen el *greedy meshing* para cubos completos y
dibujan los demás quads del modelo horneado. Sin `.jar`, todo cae al
`shape.rs` actual.

**Tecnologías:** Rust 2021, serde_json, zip, rayon, glam, wgpu/egui (GUI),
proptest (nuevo, dev-dependency), criterion (ya en cantera-world).

**Spec:** `docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md`

## Restricciones globales

- Nada de Mojang en el repo: los fixtures de modelos y texturas se escriben a
  mano en las pruebas (con el `Zip`/`fake_jar` de `assets.rs` en pruebas).
- Rendimiento: frame GUI ≤ 3,81 ms (DamagedHelmet tamaño 64, procedimiento de
  `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`); `big_world`
  ≤ 1,96 s y ≤ 86 MB; latencia de recarga ≤ +5 % (`pueblo` 33, `ciudad` 95,
  `terreno` 500 ms).
- Un bloque con modelo roto nunca hace fallar la carga: aviso una vez
  (`Report::warn`) y respaldo a `shape.rs`.
- Determinismo: el mismo `.jar` y estado dan siempre los mismos quads (también
  en variantes aleatorias ponderadas, elegidas por posición).
- Cada tarea termina con `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace` en verde.
- Commits con mensaje convencional y la línea
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Las pruebas con un `.jar` real se marcan `#[ignore]` y leen la ruta de
  `CANTERA_TEST_JAR`; se corren con `cargo test --release -- --ignored`.

## Puntos a vigilar (inputs que el spec implica y es fácil romper)

1. **`.jar` de una versión más nueva que `VERSIONS`** (p. ej. 26.3): sus
   bloques deben validar y `mc_version` debe aceptarla → prueba en Tarea 1.
2. **Resource pack que sobrescribe un modelo con `parent` en bucle o un
   modelo inexistente** → respaldo y un solo aviso; prueba en Tarea 3.
3. **Multipart con `when` en `OR` y valores con `|`** (`"north": "low|tall"`,
   muros y redstone) → prueba en Tarea 3.
4. **Elemento rotado 45° con `rescale: true`** (plantas cruzadas, antorcha de
   pared a 22,5°) queda dentro de la celda → prueba de propiedad en Tarea 4.
5. **Mundo que mezcla bloques horneados con cubos de respaldo junto a una
   frontera de sección** → caras ocultas correctas; prueba en Tarea 6.

---

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/cantera-core/src/catalog.rs` (nuevo) | `BlockCatalog`: unión tablas + `.jar`, catálogo activo global |
| `crates/cantera-core/src/version.rs` | versiones registradas en tiempo de ejecución |
| `crates/cantera-core/src/model/mod.rs` (nuevo) | tipos públicos `BakedModel`, `BakedQuad`, `Face` |
| `crates/cantera-core/src/model/json.rs` (nuevo) | serde de blockstate y modelo |
| `crates/cantera-core/src/model/resolve.rs` (nuevo) | estado → lista de modelos con `x`/`y`/`uvlock`; cadena `parent`; alias |
| `crates/cantera-core/src/model/bake.rs` (nuevo) | elementos → quads; `occludes`, `full_cube` |
| `crates/cantera-core/src/model/cache.rs` (nuevo) | `BakedCache` por estado, perezoso y en paralelo; respaldo a `shape.rs` |
| `crates/cantera-world/src/block.rs` | validación contra el catálogo activo |
| `crates/cantera-world/src/{connect,weather}.rs` | `is_full_cube` en vez de `shape_of == Cube` |
| `crates/cantera-cli/src/main.rs` | `cantera blocks refresh` |
| `crates/cantera-gui/src/view/{mesher,atlas,render}.rs`, `app.rs`, `jobs.rs` | quads libres y texturas de cualquier modelo |
| `crates/cantera-render/src/{mesh,raster,gpu}.rs` | quads libres coloreados |
| `crates/cantera-py/src/lib.rs`, `python/cantera/__init__.pyi` | `cantera.use_client(jar=…, packs=…)` mínimo para render |

---

### Tarea 1: `BlockCatalog` y versiones en tiempo de ejecución — **luna**

**Archivos:**
- Crear: `crates/cantera-core/src/catalog.rs`
- Modificar: `crates/cantera-core/src/lib.rs` (módulo + reexport), `crates/cantera-core/src/version.rs`, `crates/cantera-world/src/block.rs:97-108`
- Pruebas: en `catalog.rs` (`#[cfg(test)]`), `crates/cantera-world/tests/catalog.rs` (nuevo)

**Interfaces:**
- Produce:
  - `pub enum BlockSource { Bundled, Jar, Both }`
  - `pub struct CatalogBlock { pub info: BlockInfo, pub source: BlockSource }`
  - `pub struct BlockCatalog { … }` con
    `pub fn bundled() -> BlockCatalog`,
    `pub fn from_client(jars: &[PathBuf], packs: &[PathBuf], report: &dyn Report) -> Result<BlockCatalog>`,
    `pub fn get(&self, id: &str) -> Option<&CatalogBlock>` (ignora el estado),
    `pub fn blocks(&self) -> &[CatalogBlock]` (ordenados por id),
    `pub fn jars(&self) -> &[PathBuf]`, `pub fn packs(&self) -> &[PathBuf]`.
  - `pub fn active() -> Arc<BlockCatalog>` y `pub fn install(catalog: BlockCatalog)` (global con `RwLock<Arc<_>>`; por defecto `bundled()`).
  - `version::register(name: &str, data_version: i32)` y `version::find` / `version::latest` que también consultan las registradas (la lista estática sigue igual; las nuevas se guardan con `Box::leak` en un `RwLock<Vec<&'static McVersion>>`).

- [x] **Paso 1: pruebas que fallan** (en `catalog.rs`, usando `assets::tests::Zip` para un `.jar` falso con `version.json` de `"id": "26.3", "world_version": 4900` y blockstates `stone.json` y `copper_lantern_new.json` con variantes `"facing=north"`/`"facing=south"`):
  - `from_client_adds_jar_only_blocks`: `get("minecraft:copper_lantern_new")` existe con `source == Jar` y propiedad `facing == ["north","south"]`; `get("minecraft:stone").source == Both`.
  - `bundled_blocks_survive_without_jar_entry`: un bloque de la tabla que el `.jar` falso no trae sigue con `source == Bundled`.
  - `install_switches_active`: tras `install(cat)`, `active().get("minecraft:copper_lantern_new")` es `Some`; restaurar con `install(BlockCatalog::bundled())` (prueba serializada con un `Mutex` estático de pruebas).
  - `newer_jar_registers_version`: tras `from_client`, `version::find("26.3")` es `Ok` con `data_version == 4900` y `version::latest().name == "26.3"`.
  - En `crates/cantera-world/tests/catalog.rs`: `parse_accepts_jar_block_after_install` (`BlockId::parse("copper_lantern_new[facing=south]")` es `Ok` tras instalar y `Err` con `facing=east`).
- [x] **Paso 2:** `cargo test -p cantera-core catalog` y `cargo test -p cantera-world --test catalog` → fallan (no existe `catalog`).
- [x] **Paso 3:** implementar. `from_client` usa `build_registry(jars, report)` para los `.jar` y lee blockstates de los packs con `Layers`; une por id (propiedades del `.jar` más nuevo ganan; `added` de la tabla incluida si existe). Si el `world_version` del `.jar` más nuevo no está en `VERSIONS`, llama a `version::register`. `BlockId::parse` consulta `catalog::active()` en lugar de `BlockRegistry::bundled()`; las sugerencias (`suggest`) también buscan en el catálogo activo.
- [x] **Paso 4:** las mismas pruebas pasan, más `cargo test --workspace`.
- [x] **Paso 5:** commit `feat(core): runtime block catalog from client jars`.

### Tarea 2: `cantera blocks refresh` — **luna**

**Archivos:**
- Modificar: `crates/cantera-cli/src/main.rs:46-66` (variante nueva de `BlocksCommand`), `crates/cantera-core/src/version.rs:14-15` (comentario), `README.md` (sección "Regenerating the color table": añadir el comando)
- Pruebas: `crates/cantera-cli/tests/blocks_refresh.rs` (nuevo)

**Interfaces:**
- Consume: `build_registry`, `colorgen` (constructor de la tabla de color existente en `colorgen.rs:77`).
- Produce: `cantera blocks refresh --jar <jar>… [--resource-pack <zip>…] --data-dir <dir>` que escribe `<dir>/block_states.json` y `<dir>/blocks.json` en un solo paso; sin `--force` no sobrescribe.

- [x] **Paso 1: pruebas que fallan** (con un `.jar` falso escrito en la prueba, como hacen las pruebas de `colors build` existentes):
  - `refresh_writes_both_tables`: tras correr el binario, ambos archivos existen y parsean con `BlockRegistry::from_json` y `BlockTable` (la carga que ya existe en `blocks.rs`).
  - `refresh_is_deterministic`: dos corridas dan bytes idénticos.
  - `refresh_refuses_overwrite_without_force`: código de salida ≠ 0 y archivos sin tocar.
- [x] **Paso 2:** `cargo test -p cantera-cli --test blocks_refresh` → falla.
- [x] **Paso 3:** implementar la subcomando reutilizando el código de `Blocks::Build` y `Colors::Build`. Actualizar el comentario de `VERSIONS` a: "Una release nueva: una línea aquí y `cantera blocks refresh --jar … --data-dir crates/cantera-core/data --force`."
- [x] **Paso 4:** pruebas en verde.
- [x] **Paso 5:** commit `feat(cli): blocks refresh regenerates both block tables`.

### Tarea 3: tipos JSON y resolución de modelos — **terra**

**Archivos:**
- Crear: `crates/cantera-core/src/model/mod.rs`, `model/json.rs`, `model/resolve.rs`
- Modificar: `crates/cantera-core/src/lib.rs` (`pub mod model;`), `crates/cantera-core/src/assets.rs` (hacer `Layers` y `Zip` de pruebas accesibles al módulo `model` con `pub(crate)`)
- Pruebas: `#[cfg(test)]` en `resolve.rs`

**Interfaces:**
- Produce:
  - `pub enum Face { East, West, Up, Down, South, North }` en el orden de `FACE_DIRS` (+X, −X, +Y, −Y, +Z, −Z), con `fn index(self) -> usize`.
  - `pub(crate) struct ModelRef { pub model: String, pub x: u16, pub y: u16, pub uvlock: bool }`
  - `pub(crate) struct ResolvedModel { pub elements: Vec<json::Element>, pub textures: HashMap<String, String>, pub ambient_occlusion: bool, pub builtin: Option<String> }` (`builtin` = `"builtin/entity"` u otro `builtin/*`; lo usa el sub-plan 2)
  - `pub(crate) fn select(blockstate: &json::BlockState, props: &BTreeMap<String,String>, seed: u64) -> Vec<ModelRef>`
  - `pub(crate) fn resolve(layers: &mut Layers, model: &str) -> Result<ResolvedModel, ModelError>` donde `ModelError` es `Missing(String) | Cycle(String) | TooDeep(String)`.
  - `pub(crate) fn texture_path(textures: &HashMap<String,String>, reference: &str) -> Option<String>` (sigue `#alias`, devuelve `block/stone` sin `minecraft:`).

- [x] **Paso 1: pruebas que fallan** (fixtures JSON escritos en la prueba):
  - `variant_matches_partial_keys`: blockstate con `"facing=east,half=bottom"` elige ese modelo para `facing=east,half=bottom,shape=straight,waterlogged=false`.
  - `weighted_variant_is_deterministic`: lista con pesos 1 y 3; misma `seed` → mismo modelo; las semillas 0..1000 reparten ≈ 25/75 % (±5 %).
  - `multipart_or_and_pipe`: `when: {"OR":[{"north":"low|tall"},{"up":"true"}]}` aplica con `north=tall` y con `up=true`, no con `north=none,up=false`; `when: {"AND":[…]}` exige ambos.
  - `parent_chain_merges_textures`: hijo define `"all": "block/x"` y el padre `cube_all` define elementos con `#all` → `texture_path(.., "#all") == Some("block/x")`; los elementos vienen del padre.
  - `parent_cycle_is_error`: `a → b → a` da `ModelError::Cycle`.
  - `chain_over_16_is_too_deep`.
  - `missing_model_is_error`.
  - `builtin_entity_is_reported`: modelo con `"parent": "builtin/entity"` → `builtin == Some("builtin/entity")`.
  - `namespaced_model_strips_minecraft`: `"minecraft:block/stone"` y `"block/stone"` resuelven igual.
- [x] **Paso 2:** `cargo test -p cantera-core model::resolve` → falla.
- [x] **Paso 3:** implementar con serde (`#[serde(untagged)]` para variante simple/lista y `when` simple/`OR`/`AND`). La elección ponderada: `seed % suma_de_pesos` recorriendo la lista. Los elementos del hijo reemplazan a los del padre solo si el hijo define `elements` (regla del juego).
- [x] **Paso 4:** pruebas en verde.
- [x] **Paso 5:** commit `feat(core): parse and resolve client block models`.

> **Checkpoint 1:** parar aquí para que ian revise las tareas 1–3.

### Tarea 4: horneado de elementos a quads — **terra**

**Archivos:**
- Crear: `crates/cantera-core/src/model/bake.rs`
- Modificar: `crates/cantera-core/src/model/mod.rs`, `crates/cantera-core/Cargo.toml` (`proptest = "1"` en `[dev-dependencies]`)
- Pruebas: `#[cfg(test)]` en `bake.rs` + `proptest!`

**Interfaces:**
- Consume: `ModelRef`, `ResolvedModel`, `texture_path` (Tarea 3).
- Produce (en `model/mod.rs`, públicos):
  ```rust
  pub struct BakedQuad {
      pub pos: [[f32; 3]; 4],   // en bloques, 0..1 dentro de la celda
      pub uv: [[f32; 2]; 4],    // 0..1 dentro de la textura
      pub texture: Arc<str>,    // "block/oak_planks"
      pub tint: Option<u8>,
      pub cull: Option<Face>,   // se oculta si el vecino de esa cara la tapa
      pub normal: [f32; 3],
      pub shade: bool,
  }
  pub struct BakedModel {
      pub quads: Vec<BakedQuad>,
      pub occludes: [bool; 6],  // tapa por completo la cara vecina
      pub full_cube: bool,      // un solo elemento 0..16 opaco con 6 caras con cullface
      pub translucent_hint: bool, // sin cullface en alguna cara o render_type translucent
  }
  ```
  `pub(crate) fn bake(parts: &[(ModelRef, ResolvedModel)]) -> BakedModel`.

- [x] **Paso 1: pruebas que fallan:**
  - `cube_all_bakes_six_culled_faces`: `cube_all` → 6 quads, cada `cull == Some(cara)`, `full_cube == true`, `occludes == [true; 6]`.
  - `slab_bottom_not_full`: elemento 0..8 en Y → `full_cube == false`, `occludes[Down] == true`, `occludes[Up] == false`.
  - `y90_rotates_faces_and_cull`: escalera con `y: 90`: el quad que era `North` pasa a `East` en `cull` y normal.
  - `uvlock_keeps_uv_world_aligned`: con `y: 90, uvlock: true` la uv de la cara superior es igual a la de `y: 0`.
  - `face_rotation_90_shifts_uv`: `"rotation": 90` en la cara rota las 4 uv una posición.
  - `default_uv_from_element_bounds`: sin `uv`, la cara `north` de un elemento 2..14 en X usa uv `[2/16, 14/16]` en u.
  - `multipart_concatenates`: valla con poste + brazo norte → quads de ambos.
  - Proptest `baked_quads_stay_in_cell`: elementos aleatorios con `from`/`to` en 0..16, rotación en {−45, −22.5, 0, 22.5, 45} en cualquier eje, `rescale` aleatorio, `x`/`y` en {0,90,180,270} → todas las `pos` dentro de [−0,5, 1,5] (el juego permite desbordar un poco) y, con `rescale: false`, la distancia entre vértices se conserva (±1e-4); normales unitarias (±1e-4); `bake` dos veces da lo mismo.
- [x] **Paso 2:** `cargo test -p cantera-core model::bake` → falla.
- [x] **Paso 3:** implementar. Rotación de elemento alrededor de `origin/16`; `rescale` escala los ejes no rotados por `1/cos(ángulo)` como el juego. Después rotar el modelo `x` (alrededor de X) y luego `y` (alrededor de Y, sentido del juego: `y: 90` lleva norte a este) con centro 0,5. `uvlock` contrarrota las uv de caras paralelas al eje rotado. `occludes[f]` es verdadero si un elemento sin rotación cubre 0..16 × 0..16 en esa cara y está pegado a ella.
- [x] **Paso 4:** pruebas en verde.
- [x] **Paso 5:** commit `feat(core): bake model elements into quads`.

### Tarea 5: `BakedCache`, respaldo y uso en `cantera-world` — **luna**

**Archivos:**
- Crear: `crates/cantera-core/src/model/cache.rs`
- Modificar: `crates/cantera-core/src/model/mod.rs`, `crates/cantera-core/src/catalog.rs` (el catálogo instalado lleva su `BakedCache`), `crates/cantera-world/src/connect.rs:60-134`, `crates/cantera-world/src/weather.rs:109`
- Pruebas: `#[cfg(test)]` en `cache.rs`, `crates/cantera-world/tests/connect.rs` (casos nuevos)

**Interfaces:**
- Consume: `select`, `resolve`, `bake` (Tareas 3–4), `BlockCatalog` (Tarea 1).
- Produce:
  - `pub struct BakedCache` con `pub fn new(jars: &[PathBuf], packs: &[PathBuf], report: Arc<dyn Report + Send + Sync>) -> Result<Self>`, `pub fn get(&self, state: &str, seed: u64) -> Arc<BakedModel>` (nunca falla), `pub fn warm(&self, states: &[String])` (paralelo con rayon), `pub fn textures(&self) -> Vec<Arc<str>>` (todas las texturas usadas hasta ahora).
  - `pub fn fallback(state: &str) -> BakedModel` que convierte `shape_of(state)` (`Cube`, `Boxes`, `Cross`) en `BakedModel` con textura `"cantera:flat"`.
  - `BlockCatalog::baked(&self) -> Option<&BakedCache>` (`None` para `bundled()`).
  - `pub fn is_full_cube(state: &str) -> bool` en `model/mod.rs`: usa `active().baked()` si hay, si no `shape_of(state) == Shape::Cube`.
- La semilla de variantes: `seed = (x * 3129871) ^ (z * 116129781) ^ y` (fórmula del juego) la calculan los malladores; las variantes solo cambian textura/rotación, no `occludes`.

- [x] **Paso 1: pruebas que fallan:**
  - `cache_returns_same_arc`: dos `get` del mismo estado devuelven `Arc::ptr_eq`.
  - `broken_model_falls_back_and_warns_once`: blockstate que apunta a un modelo inexistente → `get` devuelve el `fallback`; `CollectReport` tiene exactamente 1 aviso tras 3 llamadas.
  - `warm_is_parallel_safe`: `warm` con 500 estados desde 4 hilos no entra en pánico y luego `get` no vuelve a hornear (contador interno de horneados igual a estados distintos).
  - `fallback_matches_shape`: `fallback("minecraft:oak_slab[type=bottom]")` tiene `full_cube == false` y `occludes[Down]`.
  - En `connect.rs` pruebas: con un catálogo falso donde `minecraft:test_block` hornea como losa, `connect` no conecta vallas contra él (antes `shape_of` lo veía como cubo).
- [x] **Paso 2:** pruebas fallan.
- [x] **Paso 3:** implementar con `DashMap`-equivalente sin dependencia nueva: `RwLock<FxHashMap<String, Arc<BakedModel>>>` + horneado fuera del lock. `connect.rs` y `weather.rs` cambian `shape_of(x) == Shape::Cube` por `model::is_full_cube(x)`.
- [x] **Paso 4:** pruebas en verde + `cargo test --workspace`.
- [x] **Paso 5:** commit `feat(core): cached baked models with shape fallback`.

### Tarea 6: visor de la GUI con modelos horneados — **terra**

**Archivos:**
- Modificar: `crates/cantera-gui/src/view/mesher.rs` (rasgo `Voxels`, `Shaped`, `mesh_chunk`, `Quad`), `view/atlas.rs` (teselas por clave de textura), `view/render.rs` (vértices de quads libres), `app.rs:454-500` (instalar catálogo y pedir texturas), `jobs.rs` (`Job::Textures` carga por ruta de textura además de por bloque)
- Pruebas: `#[cfg(test)]` en `mesher.rs`, `crates/cantera-gui/tests/` (nuevo `baked_view.rs`)

**Interfaces:**
- Consume: `BakedCache::get`, `BakedModel`, `BakedQuad`, `catalog::install`, `BlockCatalog::from_client` (Tareas 1, 5).
- Produce:
  - `Voxels::model(&self, block: u32) -> Option<Arc<BakedModel>>` (por defecto `None` = cubo). `Shaped::new(world, cache: Option<&BakedCache>)` precalcula un `Vec<Option<Arc<BakedModel>>>` por índice internado (los estados nuevos se añaden al internarse).
  - `mesher::Quad` gana la variante libre: `pub enum Quad { Cube(CubeQuad), Free { cell: IVec3, block: u32, quad: u16 } }` donde `CubeQuad` es la estructura actual renombrada y `quad` indexa `BakedModel::quads`. Todo usuario de `Quad` se adapta.
  - Regla de visibilidad: una cara de cubo es visible si el vecino es aire o `!occludes[cara opuesta]`; un `Free` con `cull == Some(f)` se omite si el vecino en `f` tapa la cara opuesta.
- Los cubos completos (`full_cube`) siguen en el greedy actual; texturas por cara de cubo salen del modelo horneado (6 quads) en vez de `TextureLibrary::faces`.

- [x] **Paso 1: pruebas que fallan** (con `Voxels` falso en memoria, como las pruebas existentes de `mesher.rs`):
  - `full_cubes_still_greedy_merge`: losa de 4×4 de `stone` horneado como `cube_all` → 1 quad por cara expuesta (igual que hoy).
  - `free_quads_emitted_for_non_cube`: una antorcha de pared horneada → quads `Free` = `quads.len()` del modelo.
  - `cull_against_occluding_neighbor`: losa inferior encima de piedra → la cara `Down` de la losa (`cull: Down`) no se emite porque la piedra tapa; y como `occludes[Down]` de la losa es `true`, la cara `Up` de la piedra tampoco. Losa superior encima de piedra → la cara `Up` de la piedra **sí** se emite.
  - `section_boundary_mixed_fallback` (punto a vigilar 5): bloque horneado en `x=15` de una sección y cubo de respaldo en `x=0` de la siguiente → caras ocultas iguales a las del mismo par dentro de una sección.
  - `atlas_has_every_baked_texture`: tras pedir texturas, `atlas.uv(t)` es `Some` para todo `t` de `cache.textures()`.
  - Prueba de GUI existente de carga (`test_support.rs`) sigue pasando sin `.jar` (respaldo).
- [x] **Paso 2:** pruebas fallan.
- [x] **Paso 3:** implementar. En `render.rs`, los `Free` generan 4 vértices con su `pos`, uv mapeada al rectángulo del atlas, normal para el sombreado existente y tinte por `tint` (reutilizar `tint_of` hasta el sub-plan 3). Al cargar `.jar`s (`load_textures`), construir `BlockCatalog::from_client` en el hilo de trabajo y `install` al terminar; luego `warm` con los estados internados.
- [ ] **Paso 4:** pruebas en verde; abrir la GUI con un `.jar` real y `local/real/DamagedHelmet.glb` y comprobar a ojo escaleras, vallas, antorchas, plantas (Claude, captura con `run`). *(pendiente: falta validar visualmente la GUI con el `.jar`; se están corrigiendo defectos de tinte, agua y cartel)*
- [x] **Paso 5:** medir frame (procedimiento de la restricción global) → ≤ 3,81 ms; anotar en el doc de medición. *(2,00 ms con DamagedHelmet; ver "Cierre de todos-los-bloques" en el doc de medición)*
- [x] **Paso 6:** commit `feat(gui): draw blocks from baked client models`.

> **Checkpoint 2:** parar aquí para que ian revise las tareas 4–6 (y la GUI con su `.jar`).

### Tarea 7: `cantera-render` y `cantera.use_client` — **terra**

**Archivos:**
- Modificar: `crates/cantera-render/src/mesh.rs` (`Mesh.free: Vec<FreeQuad>`), `raster.rs:244` (`render_cpu` dibuja también libres), `gpu.rs` (mismos vértices), `scene.rs:115` (`quads` → incluir libres en el recorte por región), `look.rs` (color medio por textura si hay catálogo con `.jar`), `crates/cantera-py/src/lib.rs`, `crates/cantera-py/python/cantera/__init__.pyi`
- Pruebas: `crates/cantera-render/tests/baked.rs` (nuevo), `crates/cantera-py/tests/test_use_client.py` (nuevo)

**Interfaces:**
- Consume: `BakedCache`, `catalog::active`, `catalog::install` (Tareas 1, 5).
- Produce:
  - `pub struct FreeQuad { pub corners: [[f32; 3]; 4], pub normal: [f32; 3], pub rgba: [u8; 4] }` en `cantera-render/src/mesh.rs`; `Mesh { opaque, clear, free_opaque: Vec<FreeQuad>, free_clear: Vec<FreeQuad>, lod }`.
  - `cantera.use_client(jar: str | list[str], packs: list[str] = []) -> int` (devuelve nº de bloques del catálogo) en Python; con docstring y en `__init__.pyi` (la prueba existente `test_stub_covers_every_public_name_with_a_docstring` debe seguir pasando).
- Color de cada `FreeQuad`: media sRGB de los píxeles no transparentes de su textura (cacheada por clave), por el tinte si lo hay; alfa = opacidad media. Sin `.jar`: `look()` actual.

- [x] **Paso 1: pruebas que fallan:**
  - `stairs_render_free_quads_with_jar_catalog`: mundo con una escalera, catálogo falso instalado → `mesh_section(..., 0).free_opaque` no vacío y `opaque` sin la caja antigua.
  - `lod_above_zero_ignores_models`: con `lod = 1` el resultado es igual al de hoy (sin libres).
  - `render_cpu_draws_free_quads`: imagen 64×64 de una antorcha: al menos 1 píxel distinto del fondo en el centro.
  - `region_crop_includes_free`: `Scene::quads(Some(region))` deja fuera los libres de fuera de la región.
  - Python `test_use_client_accepts_jar_block`: con un `.jar` falso escrito por la prueba, `cantera.use_client(jar)` > 1198 y `World().set(0,0,0,"copper_lantern_new")` funciona; `w.render(...)` produce PNG.
- [x] **Paso 2:** pruebas fallan.
- [x] **Paso 3:** implementar.
- [x] **Paso 4:** pruebas en verde (`cargo test --workspace`, `pytest crates/cantera-py/tests` con la extensión construida como en CI).
- [x] **Paso 5:** commit `feat(render): draw baked models and add cantera.use_client`.

### Tarea 8: cobertura total con `.jar` real y mediciones — **luna**

**Archivos:**
- Crear: `crates/cantera-core/tests/all_blocks.rs` (`#[ignore]`), `crates/cantera-world/benches/blocks_showcase.rs`
- Modificar: `crates/cantera-world/Cargo.toml` (`[[bench]] blocks_showcase`), `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md` (tabla nueva), `docs/proximos-pasos/pendientes-y-mejoras.md` (marcar sub-plan 1)

**Interfaces:**
- Consume: todo lo anterior.

- [x] **Paso 1: pruebas** (con `CANTERA_TEST_JAR`):
  - `every_state_bakes`: para cada bloque del catálogo y **cada combinación** de propiedades (producto cartesiano, tope 4096 por bloque con muestreo determinista si se pasa), `BakedCache::get` devuelve un modelo sin pánico y sin usar `fallback`, salvo bloques con `builtin` (lista impresa y guardada como referencia para el sub-plan 2).
  - `no_known_non_cube_drawn_as_cube`: para escaleras, losas, vallas, muros, paneles, puertas, trampillas, antorchas, botones, placas, alfombras, plantas y faroles, `full_cube == false`.
  - `every_texture_resolves`: toda `BakedQuad::texture` existe como PNG en el `.jar`.
  - `bake_all_under_budget`: hornear todos los estados por defecto (≈1198) en < 2 s en release (se ajusta a la primera medición y se fija).
- [x] **Paso 2:** `cargo test --release -p cantera-core --test all_blocks -- --ignored` en verde con el `.jar` local de ian.
- [ ] **Paso 3:** bench `blocks_showcase` (rejilla de todos los estados por defecto, mallado con `cantera-render`) y repetir las mediciones de la restricción global: frame GUI, `big_world`, latencia de recarga. Todo dentro de límites; anotar valores con commit. *(frame, `big_world` y recarga medidos y dentro de límites; pendiente el retroceso de `blocks_showcase`, 1,65 ms frente a 1,39 ms. Ver "Cierre de todos-los-bloques" en el doc de medición)*
- [x] **Paso 4:** commit `test: cover every block state with a real client jar and record timings`.

> **Checkpoint final del sub-plan 1:** ian revisa en la GUI con su `.jar` y se decide si se pasa al sub-plan 2 (entidades de bloque).

---

## Sub-planes siguientes (se detallan al terminar el anterior)

2. **Entidades de bloque fieles** — `entity_model/` produce `BakedModel` para todos los `builtin` que liste la Tarea 8 (cofres, camas, carteles con texto, estandartes con capas, cabezas con skin, shulkers, campana, decorated pot, conduit…), cacheado por estado + hash de NBT. Mayoría **terra**.
3. **Fluidos y alfa en la GUI** — `model/fluid.rs`, `waterlogged`, pasada translúcida ordenada. **terra**.
4. **GUI y MCP/Python sobre el catálogo completo** — selector por familias con miniaturas, editor de propiedades, herramienta MCP `blocks`, sugerencias, `guide()`. **luna**.
5. **Conversor** — colores por cara del `.jar`, emparejado por cara expuesta, parciales ampliados, translúcidos por opacidad. Mezcla **terra**/**luna**.

## Comando de ejecución por tarea (referencia)

```sh
codex exec -m gpt-6.1-terra -s workspace-write \
  "Implementa SOLO la Tarea N de docs/superpowers/plans/2026-12-15-todos-los-bloques-1-catalogo-horneador.md \
   (lee también docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md). TDD: primero las pruebas, \
   comprueba que fallan, implementa, deja fmt/clippy/test en verde. No hagas commit."
```

Después: Claude revisa el diff por encima, corre `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` y hace el commit de la tarea.

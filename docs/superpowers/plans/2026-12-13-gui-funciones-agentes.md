# Funciones de agentes en `cantera-gui` — Plan de implementación

> **Para agentes:** SUB-SKILL REQUERIDA: usa superpowers:subagent-driven-development (recomendado) o superpowers:executing-plans para ejecutar este plan tarea por tarea. Los pasos usan casillas `- [ ]`.

**Meta:** Que todo lo que hoy solo pueden hacer los agentes (herramientas MCP de `python -m cantera.mcp` y métodos de `cantera.World` documentados en `AGENTS.md`) se pueda hacer también desde botones, paneles y diálogos de `cantera-gui`, sobre cualquier proyecto (modelo, schematic, script o `.cantera`), con deshacer/rehacer.

**Arquitectura:** La GUI ya enlaza `cantera-world` en Rust, así que llama directo a las mismas funciones que usa `cantera-py` (sin Python). Las operaciones que mutan un `World` (`connect`, `weather`, `roof`, `arch`, `dome`, `terrain`…) se ejecutan sobre una copia materializada y el resultado se convierte en un `WorldEdit` normal con `EditedWorld::plan_set`, así entran en el historial y sobreviven a un rebase (script recargado). Lo lento (check completo, render a PNG, terreno grande) va como `Job` en el `Worker` de `jobs.rs`. Cada tarea añade un panel o una entrada de menú independiente.

**Stack:** Rust, egui/eframe 0.3x (`egui::Panel`, `egui::MenuBar`), `cantera-world`, `cantera-render` (nueva dependencia de la GUI), `egui_phosphor`.

**Spec:** No hay spec aparte; la referencia de comportamiento es `crates/cantera-py/python/cantera/mcp.py` (lista `TOOLS`) y `crates/cantera-py/python/cantera/AGENTS.md`. Convenciones de UI: `docs/superpowers/specs/2026-12-13-gui-redesign-design.md` y `docs/diseno-ui.md`.

## Inventario: qué tienen los agentes y qué falta en la GUI

| Función de agente | En la GUI hoy | Tarea |
|---|---|---|
| `build` (MCP) / script Python | Solo abrir un `.py` con `build()` | T9 (consola) |
| `check` (+`gameplay`, `floating`, `limit`, `region`) | Solo pestaña *Checks* de scripts, sin opciones | T2 |
| `render(highlight_issues=True)` | No (no hay marcas en el visor) | T2 (visor), T4 (PNG) |
| `render` a PNG (iso/top/side/slice, grid, size, region) | No | T4 |
| `describe` | No | T3 |
| `slice_text` | No | T3 |
| `save` `.litematic/.schem/.mcstructure`, mundo, partes, `.nbt`, materiales | Sí | — |
| `live_status`, `user_edits` | Implícito (no visible) | T9 |
| `guide` | No | T9 |
| `connect`, `weather`, `compact`, `fingerprint`/`stats` | No | T5 |
| `box/sphere/cylinder/dome/torus/roof/arch/sweep`, `mix` | Solo fill/clear/hollow/replace de selección | T6 |
| `terrain`, `smooth`, `erode`, `fill_air`, `overlay` | No | T7 |
| `road` (A*), `scatter` + `paste_many`, `paste(rotate, mirror)` | Solo *Guardar plantilla* | T8 |
| `sign`, `chest`, `barrel`, `banner` | No (EditedWorld no guarda entidades) | T10 |

## Global Constraints

- "Python da órdenes, Rust hace el trabajo": la GUI llama a `cantera-world` directamente; ninguna función nueva pasa por el worker de Python salvo la consola (T9).
- Toda operación que cambia bloques produce **un** `WorldEdit` y pasa por `CanteraApp::apply_edit` (deshacer/rehacer, remesh, `live.publish_edits`).
- Memoria `O(construido)`: nada nuevo asigna `O(volumen de la caja)`; las diferencias se calculan por sección (`section_keys` / `read_section`).
- Todo texto visible nuevo va en `crates/cantera-gui/src/i18n.rs` (`Strings`, con `EN` y `ES`), nunca literal en `app.rs`.
- Región por defecto de toda herramienta: la selección actual (`self.selection`) si existe, si no todo el build (`world.bounds()`), igual que `region=None` en MCP.
- Si `app.rs` crece, el código nuevo va en módulos propios (`src/world_ops.rs`, `src/panels/*.rs`); `app.rs` solo dibuja y despacha.
- Antes de cada commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Commit tras cada tarea en `main`, mensajes en inglés (`feat(gui): ...`); sin push.

## Review Focus

- Herramienta sin proyecto abierto o con mundo vacío (`bounds() == None`): botones deshabilitados, nunca pánico. → test en T1 y T5.
- Selección de 1 celda o invertida (`a > b`) como región de `roof`/`arch`/`dome`: error legible en la barra de estado, no pánico ni edición vacía en el historial. → test en T6.
- Deshacer una operación de mundo completo (connect/weather/terrain) sobre un script que luego se recarga: las celdas deben conservar el resultado (son edits de capa). → test en T1.
- Check/render sobre un build grande (≥ 4 M bloques): corre en un `Job`, la UI sigue respondiendo y un resultado viejo (`gen` anterior) se descarta. → test en T2.
- Bloque de un `Pattern`/`mix` escrito a mano que no existe: mensaje con el nombre más cercano (`CanteraError` existente), sin aplicar nada. → test en T6.

---

### Tarea 1: `world_ops` — convertir una operación de `World` en un `WorldEdit` deshacible

**Files:**
- Create: `crates/cantera-gui/src/world_ops.rs`
- Modify: `crates/cantera-gui/src/lib.rs` (declarar `pub mod world_ops;`)

**Interfaces:**
- Produces:
  - `pub fn op_edit<T>(world: &EditedWorld, region: IBox, op: impl FnOnce(&mut World) -> cantera_world::Result<T>) -> cantera_world::Result<(WorldEdit, T)>`
    Materializa (`world.materialize()`), aplica `op`, compara sección a sección dentro de `region` ampliada 1 bloque (connect cambia vecinos), y devuelve `world.plan_set(EditKind::Region, &cambios)`.
  - `pub fn tool_region(sel: Option<Selection>, world: &EditedWorld) -> Option<IBox>` — selección o `bounds()`.

- [ ] **Paso 1: tests que fallan** en `world_ops.rs`:
  - `op_edit_connect_is_one_undoable_edit`: mundo con dos `oak_fence` adyacentes; `op_edit(.., |w| Ok(w.connect(None)))` devuelve un edit con 2 cambios; `WorldEditStack::push` + `undo` deja los bloques como antes.
  - `op_edit_on_empty_world_is_empty`: `EditedWorld::new(Arc::new(World::new()))` → edit con `changes.is_empty()`.
  - `op_edit_survives_rebase`: aplica el edit, `rebase` con la base original, `get` sigue mostrando el bloque conectado.
  - `op_edit_error_changes_nothing`: `op` devuelve `Err` → `op_edit` devuelve `Err`, el mundo no cambia.
- [ ] **Paso 2:** `cargo test -p cantera-gui world_ops` → FAIL (no existe).
- [ ] **Paso 3:** implementar `op_edit` y `tool_region`. Diferencia: `par_iter` sobre `region.sections()`, `read_section` antes/después, recoger `(pos, after)` donde difieren y `pos` está en la región ampliada.
- [ ] **Paso 4:** `cargo test -p cantera-gui world_ops` → PASS.
- [ ] **Paso 5:** commit `feat(gui): turn world operations into undoable edits`.

### Tarea 2: Panel *Revisar* (check) para todo proyecto, con marcas en el visor

**Files:**
- Create: `crates/cantera-gui/src/panels/check.rs` (+ `src/panels/mod.rs`)
- Modify: `crates/cantera-gui/src/jobs.rs` (`Job::Check`, `Output::Checked`), `crates/cantera-gui/src/app.rs` (pestaña en el panel inferior para cualquier proyecto; dibujo de marcas en `viewport`), `src/i18n.rs`

**Interfaces:**
- Consumes: `tool_region` (T1).
- Produces:
  - `Job::Check { world: World, region: IBox, opts: CheckOptions }` → `Output::Checked(CheckReport)` en un lane propio (no cancela conversiones, como `Textures`).
  - `pub struct CheckPanel { pub floating: bool, pub gameplay: bool, pub limit: usize, pub report: Option<CheckReport>, pub show_marks: bool }`
  - `pub fn issue_color(kind: IssueKind, pal: &Palette) -> Color32` — rojo (`pal.danger`) estructura/física, cian fluido suelto, ámbar (`pal.warning`) floating/too_new/blocked_access; mismo criterio que `highlight_issues` en `AGENTS.md`.
- La pestaña *Checks* del script reutiliza `CheckPanel` para la lista (scripts siguen usando el check incremental de `ScriptSession`; los demás proyectos usan el botón *Revisar*).
- Opciones visibles: *Flotantes*, *Jugabilidad* (`gameplay`), *Límite* (DragValue 1..=1000, por defecto 50), *Solo selección*. Totales por tipo (`report.totals`) como chips encima de la lista.
- Marcas: con `show_marks`, cada issue con `pos` se dibuja con `paint_box_outline` (`app.rs:3057`) en su color; clic en la lista centra la cámara (comportamiento actual).

- [ ] **Paso 1: tests que fallan:** `check_job_reports_loose_water` (jobs.rs: mundo con `water` sobre aire → `Output::Checked` con un `IssueKind::LooseFluid`); `stale_check_is_dropped` (dos `submit`, solo llega el último `gen`); `issue_colors_follow_agents_md` (tres tipos → tres colores distintos).
- [ ] **Paso 2:** `cargo test -p cantera-gui check` → FAIL.
- [ ] **Paso 3:** implementar job, panel y marcas; `data_version` de `CheckOptions` sale de la versión elegida en el combo (`version_combo`).
- [ ] **Paso 4:** tests PASS; abrir `examples/` con un error a propósito y ver marcas (skill `run`).
- [ ] **Paso 5:** commit `feat(gui): check any build with options and issue marks`.

### Tarea 3: Panel *Inspeccionar*: `describe` y `slice_text`

**Files:**
- Create: `crates/cantera-gui/src/panels/inspect.rs`
- Modify: `app.rs` (nueva pestaña del panel inferior), `i18n.rs`

**Interfaces:**
- Consumes: `tool_region` (T1).
- Produces: `pub struct InspectPanel { pub axis: SliceAxisPick, pub value: i32, pub text: String }`, `pub enum SliceAxisPick { Y, X, Z }`, `pub fn inspect_text(world: &World, pick: InspectPick, region: Option<IBox>) -> String` donde `InspectPick = Describe | Slice(SliceAxis)`.
- Botones: *Resumen* (`World::describe(region, 10)`), *Corte* (eje + valor; el valor por defecto es la `y` de la celda bajo el cursor o el centro de la selección). Texto en monospace dentro de `ScrollArea`, botón *Copiar* (`ui.ctx().copy_text`). Error de `slice_text` (plano > 128×128) se muestra tal cual, en `pal.warning`.

- [ ] **Paso 1: tests que fallan:** `describe_mentions_main_block` (caja de `stone_bricks` → texto contiene `stone_bricks`); `slice_text_matches_python` (mismo mundo que `crates/cantera-py/tests/test_check.py` usa para `slice_text` → misma cadena); `slice_too_big_is_message` (plano 200×200 → texto de error, no pánico).
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): describe and text slices of the build`.

### Tarea 4: *Guardar imagen…* (render a PNG con las vistas del agente)

**Files:**
- Modify: `crates/cantera-gui/Cargo.toml` (`cantera-render = { path = "../cantera-render" }`), `jobs.rs` (`Job::Render`), `app.rs` (Archivo → *Guardar imagen…* y diálogo), `i18n.rs`
- Create: `crates/cantera-gui/src/panels/render_dialog.rs`

**Interfaces:**
- Consumes: `CheckPanel.report` (T2) para las marcas.
- Produces: `Job::Render { world: World, opts: cantera_render::Options, slice_y: Option<i32>, path: PathBuf }` → `Output::Rendered(PathBuf)`; `pub struct RenderDialog { view: ViewPick, corner: u8, side: Side, slice_y: i32, size: [u32; 2], grid: bool, highlight: bool, use_selection: bool }`.
- Vistas: Iso (esquina NE/SE/SW/NW → `corner` 0..=3), Superior, Lateral (N/S/E/O), Corte (`slice_y`, mismo camino que `"slice"` en `crates/cantera-py/src/render.rs:245`, usando `cantera_render::slice_image`), *Cámara actual* (`View::Free` con `eye/target/fov` de `self.camera`). Tamaño por defecto 1024×768. `highlight` convierte el último `CheckReport` en `opts.markers`.

- [ ] **Paso 1: tests que fallan:** `render_job_writes_png` (caja 4³ → archivo existe y empieza con la firma PNG); `render_slice_needs_layer_in_bounds` (y fuera → `Err` legible); `free_view_uses_camera` (conversión `OrbitCamera` → `View::Free` conserva `target`).
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar (backend `Auto`; si no hay GPU cae a CPU como en Python). **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): save pictures of the build like the render tool`.

### Tarea 5: Menú *Herramientas*: conectar, envejecer, estadísticas

**Files:**
- Create: `crates/cantera-gui/src/panels/world_tools.rs`
- Modify: `app.rs` (`menu_bar`: nuevo `ui.menu_button(s.menu_tools, …)`), `i18n.rs`

**Interfaces:**
- Consumes: `op_edit`, `tool_region` (T1).
- Produces: `pub fn connect_edit(world: &EditedWorld, region: IBox) -> Result<(WorldEdit, u64)>`; `pub fn weather_edit(world: &EditedWorld, region: IBox, opts: &WeatherOpts) -> Result<(WorldEdit, u64)>`; `pub struct WeatherDialog { snow_on: bool, snow_above: i32, moss_on: bool, moss_near_water: u32, wear: f64, seed: u64 }`.
- Entradas: *Conectar vallas/muros/paneles/escaleras* (sin diálogo; barra de estado "N bloques cambiados"), *Envejecer…* (diálogo: nieve desde altura, musgo cerca del agua 0..=`MAX_MOSS_RADIUS`, desgaste 0.0..=1.0, semilla), *Estadísticas* (ventana con bloques totales, secciones, memoria `memory_bytes`, `fingerprint` en hex con botón copiar). Todas deshabilitadas sin mundo.

- [ ] **Paso 1: tests que fallan:** `connect_edit_counts_changed` (vallas en L → n > 0; segunda llamada sobre el resultado → 0); `weather_edit_is_deterministic` (misma semilla → mismos cambios); `tools_disabled_without_world` (helper `fn tools_enabled(&Project) -> bool` falso sin mundo y con mundo vacío).
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): connect, weather and stats from the Tools menu`.

### Tarea 6: Formas desde la selección + editor de patrón (`mix`)

**Files:**
- Create: `crates/cantera-gui/src/panels/shapes.rs`, `crates/cantera-gui/src/panels/pattern.rs`
- Modify: `app.rs` (`selection_row`: botón *Forma…* abre la ventana), `i18n.rs`

**Interfaces:**
- Consumes: `op_edit` (T1), `self.active` (bloque activo) y `self.selection`.
- Produces:
  - `pub struct PatternEditor { pub entries: Vec<(String, u32)>, pub seed: u64 }` + `pub fn to_pattern(&self) -> Result<Pattern>` (un bloque → `Pattern` simple; varios → `cantera_world::mix`). Por defecto, una entrada con el bloque activo.
  - `pub enum ShapeKind { Box { hollow: bool }, Sphere, Cylinder { axis: Axis }, Dome { hollow: bool }, Torus { minor: f64, axis: Axis }, Roof { kind: RoofKind, stairs: String, slab: String, full: Option<String> }, Arch { rise: i32, thickness: i32 } }`
  - `pub fn shape_edit(world: &EditedWorld, sel: Selection, kind: &ShapeKind, pat: &Pattern) -> Result<WorldEdit>` — la selección da caja/centro/radio (`radio = min(lado)/2`); `Arch` usa `sel.a` y `sel.b` como pilares (exige misma `y`, el error de `World::arch` se muestra tal cual); `Roof` usa la selección como `footprint`.
- Vista previa: contorno de la caja afectada con `paint_box_outline` mientras la ventana está abierta.

- [ ] **Paso 1: tests que fallan:** `sphere_fills_inside_selection` ; `roof_gable_uses_stairs_facing` (techo sobre 5×5 → contiene `oak_stairs[facing=north` y `facing=south`); `arch_needs_same_height` (pilares a distinta `y` → `Err`, sin edit); `tiny_selection_is_error_not_panic` (selección 1×1×1 para dome/roof → `Err` o edit válido, nunca pánico); `unknown_block_in_mix_suggests_name` (`"stone_brik"` → error que contiene `stone_bricks`).
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): shapes, roofs, arches and mixed patterns from the selection`.

### Tarea 7: Terreno: generar, suavizar, erosionar, nivel de agua

**Files:**
- Create: `crates/cantera-gui/src/panels/terrain.rs`
- Modify: `jobs.rs` (`Job::Terrain` en el lane de conversión, cancelable), `app.rs` (Herramientas → *Terreno…*), `i18n.rs`

**Interfaces:**
- Consumes: `op_edit` (T1), `PatternEditor` (T6) para `top`/`fill`/`deep`.
- Produces: `pub struct TerrainParams { size: [u32; 2], origin: IVec3, noise: NoiseSpec, top: String, fill: String, deep: String, water_level: Option<i32> }`; `pub enum TerrainOp { Generate(TerrainParams), Smooth { iterations: u32 }, Erode { iterations: u32, talus: f32 }, Overlay { depth: i32 } }`; `pub fn terrain_edit(world: &EditedWorld, region: IBox, op: &TerrainOp) -> Result<WorldEdit>`.
- *Generar* usa la misma receta que `c.noise.heightmap` (ver `crates/cantera-py/python/cantera/noise.py` para los valores por defecto de `NoiseSpec`) y `World::terrain`; el nivel de agua llama a `fill_air` con `water`. Suavizar/erosionar/overlay actúan sobre la región (T1).

- [ ] **Paso 1: tests que fallan:** `generate_same_seed_same_fingerprint`; `water_fills_only_air_below_level`; `smooth_on_empty_region_is_noop`.
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): terrain generation and shaping`.

### Tarea 8: Caminos (A*), dispersión y pegar plantillas

**Files:**
- Create: `crates/cantera-gui/src/panels/road.rs`, `crates/cantera-gui/src/panels/paste.rs`
- Modify: `tools.rs` (nuevo `Tool::Path` que acumula puntos clicados; `Tool::Paste` que pega en la celda clicada), `app.rs`, `i18n.rs`

**Interfaces:**
- Consumes: `op_edit` (T1); plantillas cargadas de `.litematic/.schem` (mismo cargador que `Job::OpenSchematic`).
- Produces: `pub struct RoadParams { width: u32, block: String, max_slope: Option<u32>, slab: Option<String>, max_cut: u32, bridge: bool }`; `pub fn road_edit(world: &EditedWorld, points: &[IVec2], p: &RoadParams) -> Result<WorldEdit>` (sin `max_slope` → camino recto, como Python; sin ruta → el `PathError` se muestra, nada se aplica); `pub struct PasteParams { template: Arc<Template>, rotate: RotatePick, mirror: Option<Axis>, mode: PasteMode, count: u32, min_dist: f64, seed: u64 }` con `RotatePick = Fixed(u16) | Random`; `pub fn paste_edit(..)` y `pub fn scatter_edit(..)` (usa `World::scatter` + `paste_many`).
- Los puntos del camino se dibujan como marcadores; *Enter* aplica, *Esc* cancela.

- [ ] **Paso 1: tests que fallan:** `road_unreachable_is_error_not_line`; `paste_rotate_90_turns_stairs`; `scatter_same_seed_same_spots`.
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): roads, template paste and scatter`.

### Tarea 9: Panel *Agente*: guía, estado del enlace, ediciones a mano y consola Python

**Files:**
- Create: `crates/cantera-gui/src/panels/agent.rs`
- Modify: `app.rs` (pestaña o panel lateral *Agente*; indicador en `status_bar`), `live.rs` (exponer `pub fn client_connected(&self) -> bool` y `pub fn pending_edits(&self) -> usize` si no existen), `script/mod.rs` (sesión de consola), `i18n.rs`

**Interfaces:**
- Consumes: `crate::live::Live`, `ScriptSession`/`Pool` existentes.
- Produces:
  - Indicador en la barra de estado: *Agente conectado* / *Esperando agente* / *Enlace apagado* (`CANTERA_NO_LIVE`).
  - Botón *Copiar config MCP*: copia `{"command": "python", "args": ["-m", "cantera.mcp"]}`.
  - *Guía*: `include_str!("../../cantera-py/python/cantera/AGENTS.md")` en una ventana con scroll (lo mismo que la herramienta `guide`).
  - Lista *Ediciones a mano pendientes* (lo que `user_edits` devolverá al agente): `x y z bloque`.
  - *Consola* (equivalente a la herramienta `build`): editor multilínea; *Ejecutar* escribe `~/.cantera/console/console.py` con el prefijo `import cantera as c; w = c.World()` + el código + `w.save()` y lo corre con el `Pool` existente como si fuera un script abierto. Reglas del worker en `crates/cantera-py/python/cantera/_worker.py` (`w.save()` sin ruta = mostrar). Casilla *Reiniciar* = `reset`.
- [ ] **Paso 1: tests que fallan:** `console_script_has_prelude_and_save` (función pura `fn console_source(code: &str) -> String`); `live_status_text` (tres estados → tres textos de `Strings`); en `tests/worker.rs`, `console_run_shows_a_box` (código `w.box((0,0,0),(1,1,1),"stone")` → delta con 8 bloques), saltado sin Python como los tests existentes.
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS.
- [ ] **Paso 5:** commit `feat(gui): agent panel with guide, link status and Python console`.

### Tarea 10: Entidades de bloque: cartel, cofre, barril, estandarte

**Files:**
- Modify: `crates/cantera-world/src/edited.rs` (capa de entidades en `EditedWorld` + `WorldChange::Entity { pos, before: Option<Value>, after: Option<Value> }`, incluida en `materialize`), `crates/cantera-world/tests/edited.rs`, `crates/cantera-gui/src/project_file.rs` (guardar/cargar entidades en `.cantera`, subir versión de formato y conservar lectura de `testdata/v1.cantera`)
- Create: `crates/cantera-gui/src/panels/entity.rs`

**Interfaces:**
- Consumes: `cantera_world::{sign, container, banner, CONTAINER_SLOTS, DYES, MAX_SIGN_LINE}`.
- Produces: `EditedWorld::plan_entity(&self, pos: IVec3, block: BlockId, nbt: Option<Value>) -> WorldEdit` (bloque + entidad en un solo edit); en la GUI, con una selección de 1 celda: *Cartel…* (4 líneas ≤ `MAX_SIGN_LINE`, brillo, color), *Cofre…/Barril…* (lista `item, cantidad, ranura`), *Estandarte…* (color + patrones de `DYES`).
- Es la tarea más grande y toca `cantera-world`: ejecutarla al final y por separado.
- [ ] **Paso 1: tests que fallan:** `entity_edit_undo_removes_entity`; `materialize_keeps_entities` (export `.schem` contiene el texto del cartel); `sign_line_too_long_is_error`; `v1_project_still_opens`.
- [ ] **Paso 2:** FAIL. **Paso 3:** implementar. **Paso 4:** PASS (`cargo test --workspace`).
- [ ] **Paso 5:** commit `feat(gui): signs, chests, barrels and banners`.

### Tarea 11: Documentación y cierre

**Files:**
- Modify: `README.md` (sección del GUI: lista de nuevas herramientas), `CHANGELOG.md`, `crates/cantera-py/python/cantera/AGENTS.md` (una línea: lo que el agente hace también lo puede hacer la persona en el GUI, y `user_edits` lo reporta)
- [ ] **Paso 1:** actualizar la tabla de inventario de este plan marcando cada fila hecha.
- [ ] **Paso 2:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` → todo verde.
- [ ] **Paso 3:** commit `docs: document the agent tools now available in the GUI`.

## Orden recomendado

T1 → T2 → T3 → T4 → T5 → T6 → T9 → T7 → T8 → T10 → T11. T2–T5 y T9 son independientes entre sí una vez hecha T1; T7 depende del editor de patrón de T6; T10 es la única que toca el formato de archivo y `cantera-world`.

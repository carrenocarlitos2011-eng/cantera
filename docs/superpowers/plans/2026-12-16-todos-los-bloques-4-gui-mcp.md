# Todos los bloques — Sub-plan 4: GUI y MCP/Python sobre el catálogo completo

> **Para quien ejecute:** cada tarea la implementa **Codex CLI** con el
> modelo indicado (`codex exec -m gpt-6-luna` o `-m gpt-6.1-terra`, siempre
> con `-m` y `-s workspace-write`).
> - **Sin red:** usa `cargo --offline` y solo crates de `Cargo.lock`.
> - **Sin agentes revisores:** la garantía son las pruebas.
> - Claude revisa el diff, corre fmt/clippy/test (y `pytest` en
>   `crates/cantera-py/tests`) y hace un commit por tarea en `main`.

**Objetivo:** que cualquier bloque del catálogo activo se pueda buscar, elegir
y configurar:
- **GUI:** los 1198 bloques más los del `.jar`, agrupados por familia, con
  miniatura y editor de propiedades.
- **Python:** `block_info` y `find_blocks` responden sobre el catálogo activo.
- **MCP:** herramienta `blocks`, errores con sugerencias y `guide()`
  actualizado.

**Arquitectura:**
- `cantera-core` gana `catalog::family(id) -> Family` (heurística por nombre
  y modelo, sin listas cerradas) y `catalog::suggest(name, n)`, que da los
  nombres cercanos por distancia de edición más prefijos/sufijos.
- La GUI usa `BlockCatalog::active()` en vez de `BlockTable`. Las miniaturas se
  dibujan una vez por estado con el horneador (raster CPU de `cantera-render`)
  en un `egui::TextureHandle` cacheado.
- Python/MCP envuelven esas mismas funciones.

**Spec:** `docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md` sección 5.
**Depende de:**
- sub-plan 1: `BlockCatalog::active()`, `cantera.use_client`.
- Tarea 6 del sub-plan 1: el visor.

## Restricciones globales

- Siguen vigentes los límites del sub-plan 1. Además:
  - abrir el selector con 2000 bloques no puede bloquear el frame más de
    16 ms: las miniaturas se generan perezosamente, como mucho 8 por frame,
    en un hilo de `jobs.rs`;
  - buscar en 2000 bloques tarda < 1 ms.
- La paleta del **conversor** no cambia aquí (eso es el sub-plan 5): el
  reemplazo en la GUI puede poner cualquier bloque, pero solo los de
  `blocks.json` entran al emparejado de color.
- Commits con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Puntos a vigilar

1. **Búsqueda con espacios, mayúsculas o `minecraft:`** (`"Oak Stairs"`,
   `"minecraft:oak_stairs"`) debe dar el mismo resultado → prueba en la
   Tarea 1.
2. **Nombre mal escrito** (`"oak_stair"`, `"stone_brick"`, `"glas"`): el error
   sugiere hasta 5 nombres reales, con el correcto primero → prueba en la
   Tarea 1.
3. **Estado con propiedades inválidas en el editor o en Python**
   (`facing=up` en escaleras): no se aplica, se muestra el error con los
   valores válidos → pruebas en las Tareas 2 y 3.
4. **Bloque nuevo de un `.jar` futuro sin entrada en `blocks.json`:** aparece
   en el selector con su familia y miniatura, y `block_info` dice
   `source="client"` → prueba en las Tareas 1 y 3.
5. **Miniatura de un bloque sin modelo o con modelo roto:** usa la caja de
   respaldo, nunca un hueco ni un pánico → prueba en la Tarea 2.

---

### Tarea 1: familias, búsqueda y sugerencias en el núcleo — **luna**

**Archivos:**
- Crear: `crates/cantera-core/src/catalog/family.rs`. Si `catalog.rs` sigue
  siendo un archivo, se convierte en `catalog/mod.rs`.
- Modificar: `catalog.rs`.

**Interfaces que produce:**
- `pub enum Family { Stone, Wood, Plants, Redstone, Decoration, Entities, Fluids, Colored, Other }`.
- `pub fn family(id: &str) -> Family`. Reglas por orden; gana la primera:
  1. fluidos (`water`, `lava`, `bubble_column`).
  2. bloques con `entity_kind` o los terminados en `_sign`, `_banner`,
     `_head`, `_skull`, `chest`, `shulker_box`, `_bed`.
  3. redstone (`redstone*`, `repeater`, `comparator`, `piston*`, `observer`,
     `*_button`, `*_pressure_plate`, `lever`, `hopper`, `dropper`,
     `dispenser`, `*_rail`, `rail`, `target`, `daylight_detector`,
     `tripwire*`, `sculk_sensor`, `crafter`).
  4. con color (prefijo de los 16 tintes).
  5. madera (contiene una madera del catálogo: el sufijo de `*_planks`).
  6. plantas (`Shape::Cross` en `shape.rs`, `*_leaves`, `*_sapling`, flores,
     cultivos, `vine`, `kelp`, `moss*`).
  7. piedra (`stone`, `deepslate`, `granite`, `diorite`, `andesite`, `tuff`,
     `brick`, `blackstone`, `basalt`, `sandstone`, `prismarine`, `end_stone`,
     `purpur`, `quartz`, `*_ore`, `cobble*`).
  8. decoración (`lantern`, `torch`, `candle`, `pot`, `carpet`, `glass`,
     `pane`, `chain`, `bars`).
  9. si nada encaja, `Other`.
- `pub fn search(catalog: &BlockCatalog, query: &str, family: Option<Family>, limit: usize) -> Vec<&CatalogBlock>`:
  - **Normaliza la consulta:** minúsculas, quita `minecraft:` y convierte
    espacios a `_`.
  - **Rango:** exacto, luego prefijo, luego sufijo, luego contiene; a igual
    rango, orden alfabético. Es la misma lógica que hoy tiene `find_blocks`
    en Python, que pasa a llamar a esta.
- `pub fn suggest(catalog, name, n) -> Vec<String>`:
  - Ordena por la menor de dos distancias: la de Damerau-Levenshtein y la de
    `search`. Desempata por longitud parecida.
  - El nombre correcto (`oak_stairs` para `oak_stair`) va primero.
- `CatalogBlock` expone `source: BlockSource` (`Bundled` | `Client`) y `added`.
  Si ya existen, se reusan.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - `family_examples`: una tabla de 40 ids → familia, escrita en la prueba.
  - `every_bundled_block_has_family_and_other_is_small`: `Other` es menos del
    10 % de los 1198.
  - `search_normalizes`: punto a vigilar 1.
  - `search_ranks_exact_prefix_suffix_contains`.
  - `search_filters_by_family`.
  - `suggest_typos`: punto a vigilar 2, con `oak_stair`, `stone_brick`,
    `glas`, `redstone_torh` y `diamon_ore`.
  - `client_only_block_is_searchable_with_source_client`: punto a vigilar 4,
    con el `fake_jar` de 26.3.
  - `search_2000_under_1ms`: en release, se ignora en debug.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt/clippy/test en verde.
- [x] **Paso 3:** commit `feat(core): block families, ranked search and name suggestions`.

### Tarea 2: selector, miniaturas y editor de propiedades en la GUI — **terra**

**Archivos:**
- `crates/cantera-gui/src/state.rs`: `search_blocks` pasa a usar
  `catalog::search`.
- `crates/cantera-gui/src/app.rs`: ventana de reemplazo y panel de bloque
  elegido.
- `crates/cantera-gui/src/jobs.rs`.
- Crear `crates/cantera-gui/src/thumbs.rs`.
- `crates/cantera-gui/src/test_support.rs`.

**Comportamiento:**
- **Ventana de reemplazo:**
  - pestañas por `Family` y una pestaña "Todo";
  - campo de búsqueda;
  - rejilla de miniaturas de 32 px con su nombre corto al pasar el ratón;
  - `ScrollArea::show_rows` para no dibujar lo invisible.
- **Miniaturas** (`thumbs.rs`):
  - `Thumbs::get(&mut self, ctx, state) -> Option<TextureHandle>`;
  - pide el render a un job (raster CPU iso de 64×64 del `BakedModel` con
    `cantera-render`);
  - como mucho 8 nuevas por frame; caché LRU de 4096 entradas;
  - si falla, usa la caja de respaldo (punto a vigilar 5).
- **Editor de propiedades:**
  - al elegir un bloque, cada propiedad del registro tiene un `ComboBox`
    con sus valores válidos;
  - el estado resultante se valida con el registro activo antes de aplicar;
  - si no es válido, muestra el error y no aplica (punto a vigilar 3);
  - el reemplazo usa el estado completo (`id[props]`).

- [x] **Paso 1: escribir las pruebas que fallan** (en `test_support.rs`, sin GPU):
  - `replace_picker_lists_client_blocks`.
  - `family_tab_filters`.
  - `property_editor_offers_valid_values`.
  - `invalid_state_not_applied`.
  - `thumbs_keep_at_most_eight_pending_requests`.
  - `uploads_are_bounded_per_frame_and_cancelled_results_are_skipped`.
  - `thumb_fallback_on_broken_model`.
  - `replace_uses_full_state`.
- [x] **Paso 2.** Medir el frame en release con `CANTERA_FPS=1` y
  `DamagedHelmet.glb` a 64 bloques. El máximo fue de 13,12 y 11,80 ms al abrir,
  filtrar y cerrar. En ambas corridas bajaron la media, el percentil 99 y el
  máximo al cerrar, comparados con las muestras previas a la apertura.
  El procedimiento y las cifras están en `2026-12-13-gui-redesign-medicion.md`.
- [x] **Paso 3:** fmt/clippy/test en verde. Commit
  `feat(gui): family block picker with thumbnails and state editor`.

### Tarea 3: Python y MCP — **luna**

**Archivos:**
- `crates/cantera-py/src/block.rs` (`find_blocks`, `block_info`).
- `crates/cantera-py/src/lib.rs`.
- `crates/cantera-py/python/cantera/__init__.pyi`.
- `crates/cantera-py/python/cantera/mcp.py`.
- `crates/cantera-py/python/cantera/__init__.py`, donde vive el texto de
  `guide()`.
- `AGENTS.md`, si existe y documenta las herramientas.
- `crates/cantera-py/tests/test_blocks.py`, nuevo.

**Comportamiento:**
- `find_blocks(query, limit=40, family=None)` usa `catalog::search` sobre el
  catálogo activo.
- `block_info(name)` añade estas claves:
  - `source`: `"bundled"` o `"client"`.
  - `family`.
  - `default_state`.

  Si el bloque no existe, `BlockError` lleva `did you mean: a, b, c`, con
  hasta 5 nombres de `suggest`.
- `cantera.families() -> list[str]`.
- Todo error de nombre de bloque en `World` incluye las sugerencias: `w.set`,
  `w.box` y los demás pasan por la validación de `cantera-world/src/block.rs`.
- **Herramienta MCP `blocks`:**
  - **Entrada:** `query?`, `family?`, `name?` y `limit?` (por defecto 30).
  - **Con `name`:** devuelve el `block_info` en JSON, con sus estados válidos.
  - **Si no:** devuelve una lista `id — family — source`.
  - La herramienta `render` describe que dibuja la geometría real del cliente
    si hay `.jar` (`cantera.use_client`).
- `guide()` explica:
  - `cantera.use_client(jar=..., packs=...)`;
  - `find_blocks`/`block_info` y la herramienta `blocks`;
  - que se puede usar cualquier bloque del catálogo, no solo los de color.

- [x] **Paso 1: escribir las pruebas que fallan** (pytest):
  - `test_find_blocks_ranked`.
  - `test_find_blocks_family`.
  - `test_block_info_source_family_default`.
  - `test_unknown_block_suggests`: punto a vigilar 2.
  - `test_world_set_bad_name_suggests`.
  - `test_invalid_property_lists_valid_values`: punto a vigilar 3.
  - `test_mcp_blocks_tool_search_and_name`: llama a `mcp.call` directamente.
  - `test_mcp_tools_list_includes_blocks`.
  - `test_guide_mentions_use_client_and_blocks`.
  - `test_use_client_adds_new_block`: punto a vigilar 4; arma un jar
    sintético con zipfile en la prueba.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar en verde:
  - `maturin develop --release`, o el comando de build que usen las pruebas
    existentes; se mira en `conftest.py`.
  - `pytest crates/cantera-py/tests`.
  - fmt, clippy y test.
- [x] **Paso 3:** commit `feat(py,mcp): blocks tool, suggestions and catalog-wide search`.

# Todos los bloques: sub-plan 5, el conversor 3D

> **Para quien ejecute:** cada tarea la implementa **Codex CLI** con el
> modelo indicado (`codex exec -m gpt-6-luna` o `-m gpt-6.1-terra`). Pasa
> siempre `-m` y `-s workspace-write`. **No hay red:** usa `cargo --offline`
> y solo crates de `Cargo.lock`. **No hay agentes revisores:** la garantía
> son las pruebas. Claude revisa el diff por encima, corre fmt, clippy y los
> tests, y hace un commit por tarea en `main`.

**Objetivo:** el conversor de mallas a bloques gana cuatro cosas:
- Colores medidos del `.jar` para cualquier bloque cúbico opaco del catálogo,
  incluidos los de versiones nuevas.
- Elige el bloque y su orientación según el color de **cada cara expuesta**.
- Usa formas parciales en los bordes. Hoy son losas y escaleras; se añaden
  muros, paneles, alfombras, trampillas, capas de nieve, vallas y placas.
- Acepta como translúcido cualquier bloque con píxeles semitransparentes, con
  su opacidad real.

**Arquitectura:**
- `colorgen` mide colores sobre el `BakedModel` horneado. Por cada cara del
  bloque guarda el color medio de los quads que la cubren, ponderado por área
  y por alfa. El resultado es una `FaceColorTable` en memoria y amplía
  `BlockTable` sin romper su JSON.
- El muestreo (`sample.rs`) acumula el color por eje dominante de la normal,
  en 6 cubetas.
- `matching` elige el bloque con menor error sumado sobre las caras
  expuestas. En bloques con `axis` o `facing`, prueba cada orientación válida
  y se queda con la mejor.
- Las formas parciales salen de las cajas del modelo horneado: cuánto
  volumen y qué medias celdas ocupa cada candidato.
- Sin `.jar`, todo cae a `blocks.json` y al comportamiento actual.

**Spec:** `docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md`,
sección 6.
**Depende de:** los sub-planes 1 y 3 (`RenderLayer` y alfa medido).

## Restricciones globales

- Siguen vigentes los límites del sub-plan 1.
- Nuevo límite de conversión: convertir `DamagedHelmet.glb` a tamaño 128 con
  el `.jar` no puede tardar más de +10 % que hoy sin `.jar` (bench
  `convert_helmet`). La línea base se fija en la Tarea 1 antes de cambiar
  nada.
- Sin `.jar`, la salida del conversor es **idéntica bit a bit** a la de hoy,
  con o sin color por cara. Lo verifica una prueba golden con
  `DamagedHelmet`, o con el modelo de prueba que ya usen los tests.
- Commits con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Puntos a vigilar

1. **Bloque con textura distinta por cara** (troncos, calabaza, mesa de
   crafteo, hueso): un vóxel con la cara de arriba clara y los lados oscuros
   debe elegir un tronco con `axis=y` o un bloque equivalente. Nunca un bloque
   uniforme peor. Prueba en la Tarea 3.
2. **Malla con una sola cara expuesta por vóxel** (un muro plano): solo cuenta
   esa cara, las ocultas no afectan. Prueba en la Tarea 3.
3. **Borde fino de 1/8 de bloque** (alfombra) o un poste delgado (valla): se
   elige la parcial correcta. Si el candidato no está en la paleta elegida, se
   usa el bloque entero. Prueba en la Tarea 4.
4. **`.jar` con un bloque nuevo cúbico y opaco que no está en `blocks.json`:**
   entra en la paleta `all` con su color medido y respeta el filtro de
   versión. Prueba en la Tarea 1.
5. **Textura con alfa parcial pero modelo `cutout`** (hojas): no entra como
   translúcido de `--alpha glass`. Hielo y slime sí entran, con su opacidad
   medida. Prueba en la Tarea 5.

---

### Tarea 1: colores por cara medidos del `.jar`: **luna**

**Archivos:**
- Modificar: `crates/cantera-core/src/colorgen.rs`, `blocks.rs`,
  `pipeline.rs` (`Resolved` usa la tabla del catálogo activo si hay `.jar`)
- Crear: `crates/cantera-core/benches/convert_helmet.rs`, o el lugar donde
  vivan los benches del núcleo

**Interfaces que produce:**
- `pub struct FaceColors { pub faces: [[u8; 3]; 6], pub mean: [u8; 3], pub opacity: f32 }`.
  - Orden de las caras: `Face::{Down, Up, North, South, West, East}`.
  - `opacity` va de 0 a 1 y es el alfa medio ponderado.
- `BlockColor` gana dos campos opcionales:
  - `faces: Option<[[u8; 3]; 6]>`
  - `opacity: Option<f32>`

  Los dos llevan `#[serde(default, skip_serializing_if = "Option::is_none")]`.
  Así el `blocks.json` actual se sigue leyendo y escribiendo igual.
- `pub fn measure(cache: &BakedCache, state: &str) -> Option<FaceColors>`.
  - Solo mide estados con `full_cube`, más los translúcidos con forma de cubo.
  - Promedia en espacio lineal y aplica el tinte por defecto si
    `tint.is_some()`:
    - hierba y hojas: `0x7CBD6B` / `0x48B518`
    - agua: `0x3F76E4`
- `pub fn table_from_catalog(catalog: &BlockCatalog) -> BlockTable`.
  - Recorre los estados por defecto que tienen `measure`.
  - El campo `added` sale del catálogo.
  - Se hace en paralelo con rayon y se cachea en el catálogo.

- [x] **Paso 1:** correr el bench `convert_helmet` **antes** de cambiar nada
  y anotar la línea base. *(medida después, con el binario de `7ba6c00~1`: 285 ms a 128 y 583–609 ms a 256)*
- [x] **Paso 2: pruebas que fallan.**
  - `measure_uniform_cube`
  - `measure_log_top_differs_from_side`: con texturas sintéticas, `faces[Up]`
    es distinto de `faces[North]`
  - `measure_skips_non_cube`
  - `tinted_leaves_use_default_foliage`
  - `opacity_of_half_alpha_texture_is_half`
  - `blocks_json_roundtrip_unchanged`: el JSON incluido se serializa igual,
    byte a byte
  - `client_block_enters_all_palette_with_version_filter`: punto a vigilar 4
  - `no_jar_output_identical`: golden
- [x] **Paso 3:** comprobar que fallan, implementar y dejar fmt, clippy y los
  tests en verde.
- [x] **Paso 4:** commit `feat(core): per-face block colors measured from the client jar`.

### Tarea 2: muestreo por cara: **luna**

**Archivos:** `crates/cantera-core/src/sample.rs` y los lugares que crean
`CellColor`.

**Interfaces que produce:**
- `CellColor` gana dos campos:
  - `face_sum: [Vec3; 6]`
  - `face_n: [u32; 6]`

  Cada muestra suma a la cubeta del eje dominante de su normal, con el signo
  que le toque. `sum` y `n` siguen igual.
- `pub fn exposed(cell: UVec3, surface: &SurfaceMap) -> [bool; 6]`: la cara
  está expuesta si la celda vecina no está ocupada.
- Determinismo: la suma por cubetas no puede depender del orden de los
  hilos. Se usan enteros, como ya hace `nsum`.

- [x] **Paso 1: pruebas que fallan.**
  - `cube_mesh_fills_six_buckets`
  - `plane_fills_one_bucket`
  - `bucket_sums_order_independent`: proptest que baraja el orden de las
    muestras
  - `exposed_faces_of_corner_cell`
  - `memory_growth_bounded`: `size_of::<CellColor>()` no pasa de 128 bytes.
    Si hace falta, se guarda en `[u16; 3]` cuantizado o en `[f32; 3]`.
- [x] **Paso 2:** comprobar que fallan, implementar, dejar todo en verde y
  verificar que `big_world` y `convert_helmet` siguen dentro de los límites.
- [x] **Paso 3:** commit `feat(core): sample colors per face direction`.

### Tarea 3: emparejado por cara y orientación: **terra**

**Archivos:** `crates/cantera-core/src/matching.rs` y `grid.rs` (o el lugar
donde se llama a `Matcher`).

**Interfaces que produce:**
- `Matcher::nearest_faces(&mut self, faces: &[Option<Vec3>; 6]) -> (usize, Orientation)`.
  - Cada entrada de `faces` es `Some(color lineal)` solo si la cara está
    expuesta y tiene muestras.
  - El error es la suma, sobre las caras `Some`, de la distancia perceptual
    que ya usa `nearest`. El color de cada cara se toma de `FaceColors` según
    la orientación.
- `pub enum Orientation { None, Axis(Axis), Facing(Facing) }`.
- Bloques con `axis` (troncos, pilares, bloques de hueso): se prueban x, y
  y z.
- Bloques con `facing` horizontal (calabazas talladas, hornos, telares): se
  prueban las 4 direcciones, girando la asignación de caras.
- Si todas las caras son iguales o solo hay `mean`, se usa la ruta rápida de
  hoy, que es `nearest` con caché.
- El estado de salida lleva la orientación: `oak_log[axis=x]`.
- Rendimiento: un candidato solo se evalúa por caras si su `mean` está entre
  los 8 mejores de `nearest`. Así se evita multiplicar el coste por 6×4.

- [x] **Paso 1: pruebas que fallan.**
  - `log_axis_chosen_from_top_vs_side`: punto a vigilar 1, también con
    `axis=x`
  - `pumpkin_facing_follows_face`
  - `single_exposed_face_ignores_hidden`: punto a vigilar 2
  - `uniform_faces_same_as_nearest`: con colores de cara iguales, el
    resultado coincide con `nearest`
  - `dithered_path_unchanged`
  - `prefilter_top8_keeps_optimum`: proptest con una paleta pequeña; el
    resultado con el prefiltro es igual al exhaustivo en al menos el 99 % de
    los casos y nunca peor en más de un 5 % de error
- [x] **Paso 2:** comprobar que fallan, implementar, dejar todo en verde y
  medir que `convert_helmet` queda en ≤ +10 %.
- [x] **Paso 3:** commit `feat(core): match blocks and orientation per exposed face`.

### Tarea 4: formas parciales ampliadas: **terra**

**Archivos:** `crates/cantera-core/src/slopes.rs`, `grid.rs` y `pipeline.rs`
(opción para activarlo con `slopes`), y `crates/cantera-cli/src/main.rs` si
hace falta un nombre nuevo para la opción.

**Interfaces que produce:**
- `CellShape` gana estas variantes:
  - `Wall`
  - `Pane { axis }`
  - `Carpet`
  - `Trapdoor { half, facing, open }`
  - `Snow { layers: 1..=7 }`
  - `Fence`
  - `PressurePlate`
- `pub fn coverage(cache_or_shape, state) -> u8`: una máscara de 8 medias
  celdas y el volumen en 1/16³. Sale de las cajas del modelo horneado, o de
  `shape.rs` si no hay `.jar`.
- `choose_shape` compara el patrón de medias celdas ocupadas (`sub`) y la
  normal media con la `coverage` de cada candidato. Elige la de menor
  diferencia de volumen ocupado, sin dejar huecos visibles hacia fuera.
- Materiales: la familia parcial sale del bloque elegido por color.
  Ejemplos:
  - `stone_bricks` da `stone_brick_wall`
  - `white_wool` da `white_carpet`
  - `oak_planks` da `oak_fence`, `oak_trapdoor` y `oak_pressure_plate`
  - `snow_block` da `snow[layers=n]`

  El nombre se busca en el catálogo activo: se prueban los sufijos
  `_wall`, `_pane`, `_carpet`, `_trapdoor`, `_fence` y `_pressure_plate`,
  más el caso de `stained_glass`. Si no existe o no pasa el filtro de
  paleta/versión, se usa el bloque entero (punto a vigilar 3).

- [x] **Paso 1: pruebas que fallan.**
  - `thin_bottom_layer_becomes_carpet`
  - `thin_post_becomes_fence`
  - `snow_layers_by_height`: una altura de 3/8 da `layers=3`
  - `trapdoor_on_vertical_thin_face`
  - `pane_for_thin_glass_wall`
  - `wall_for_stone_post`
  - `missing_partial_falls_back_to_full`: punto a vigilar 3
  - `version_filter_respected`
  - `existing_slab_stairs_tests_unchanged`
  - `no_jar_coverage_from_shape_rs`
- [x] **Paso 2:** comprobar que fallan, implementar y dejar todo en verde.
- [x] **Paso 3:** commit `feat(core): partial shapes for walls, panes, carpets, trapdoors, snow, fences and plates`.

### Tarea 5: translúcidos ampliados y cierre: **luna**

**Archivos:**
- `crates/cantera-core/src/slopes.rs` (`glass_for` pasa a ser genérica) y
  `pipeline.rs`
- `crates/cantera-cli/src/main.rs` (ayuda de `--alpha`)
- el doc de medición, `docs/proximos-pasos/pendientes-y-mejoras.md` y
  `docs/` del conversor si documentan `--alpha`

**Comportamiento:**
- Con `--alpha glass`, los candidatos translúcidos son los bloques del
  catálogo con `opacity < 0.95` y `RenderLayer::Translucent`: cristales
  tintados, hielo, slime, miel y otros.
- Se empareja el color **y** la opacidad de la muestra (el alfa de la malla).
  El error es la distancia de color más `k·|α_muestra − opacity|`, con
  `k = 0.5`.
- Sin `.jar`, se usa la lista de cristales de hoy con su opacidad fija.
- Los `cutout`, como las hojas, quedan fuera (punto a vigilar 5).

- [x] **Paso 1: pruebas que fallan.**
  - `ice_and_slime_are_glass_candidates`
  - `leaves_not_glass_candidate`: punto a vigilar 5
  - `opacity_drives_choice`: una muestra con α = 0.3 elige un cristal antes
    que la miel, y una con α = 0.9 elige la miel
  - `no_jar_glass_list_unchanged`: golden
- [x] **Paso 2:** comprobar que fallan, implementar y dejar todo en verde.
- [x] **Paso 3:** prueba `#[ignore]` con `CANTERA_TEST_JAR`,
  `converter_uses_client_colors`: convertir una malla sintética con el `.jar`
  real usa al menos un bloque que no está en `blocks.json`. Después, repetir
  todas las mediciones (`convert_helmet`, frame GUI, `big_world`, recarga) y
  anotarlas. *(prueba en verde con `26.2.jar`; mediciones en "Cierre de todos-los-bloques" del doc de medición)*
- [x] **Paso 4:** commit `feat(core): translucent blocks by measured opacity; record converter timings`.

**Mediciones de cierre (2026-12-16):** `convert_helmet` 128 entre +0,7 y +5,4 %
tras sacar los colores por cara de `CellColor` (`e9b1d4a`); frame GUI 2,00 ms;
`big_world` 1,66 s y 81,6 MB; recarga dentro de límites tras `5a6cd1f`. Detalle
en `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`.

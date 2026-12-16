# Todos los bloques — Sub-plan 3: fluidos y alfa

> **Para quien ejecute:** cada tarea la implementa **Codex CLI** con el
> modelo indicado:
>
> - `codex exec -m gpt-6.1-terra -s workspace-write …`
> - siempre con `-m` explícito
> - **sin red**: `cargo --offline` y solo crates de `Cargo.lock`
>
> **No hay agentes revisores**: la garantía son las pruebas. Claude revisa el
> diff por encima, corre fmt/clippy/test y hace un commit por tarea en `main`.

**Objetivo:** la GUI y `cantera-render` deben dibujar así:

- agua y lava como fluidos, con altura por `level` y superficie inclinada;
- `waterlogged=true` con su agua;
- todo lo translúcido (agua, hielo, cristal tintado, slime, miel, portal) con
  mezcla alfa correcta, ordenado de atrás hacia adelante.

**Arquitectura:**

- `cantera-core/src/model/fluid.rs` es un mallador de fluidos puro. Recibe un
  closure de vecinos y devuelve `Vec<BakedQuad>`, con las alturas de esquina
  calculadas como el juego.
- Cada `BakedQuad` gana una marca de capa (`RenderLayer`). Sale del
  `render_type` del modelo JSON, o del alfa medido de la textura si el modelo
  no lo trae.
- La GUI separa los quads translúcidos en un buffer por sección y los dibuja
  en una segunda pasada:
  - sin escribir profundidad;
  - secciones ordenadas por distancia a la cámara cada vez que la cámara cruza
    una sección;
  - dentro de la sección, quads ordenados por el centroide.

**Spec:** `docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md`,
sección 4.

**Depende de:** sub-plan 1 (quads libres en GUI/render).

## Restricciones globales

- Las del sub-plan 1:
  - frame GUI ≤ 3,81 ms;
  - `big_world` ≤ 1,96 s y ≤ 86 MB;
  - recarga ≤ +5 %;
  - nada de Mojang en el repo;
  - fmt/clippy/test en verde;
  - commit con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Medición nueva `ocean_frame`: un océano de 256×256×32 bloques de agua con
  la cámara rasante. El frame GUI debe quedar ≤ 1,5× el de `DamagedHelmet`.
  La línea base se fija en la Tarea 3.
- Se usa el primer fotograma de las texturas animadas (`water_still`,
  `water_flow`, `lava_*`). No hay animación (fuera de alcance).

## Puntos a vigilar

1. **Agua junto a un bloque `waterlogged`:** no hay cara entre ellos, y la
   altura de esquina cuenta el `waterlogged` como agua de nivel 0. Prueba en
   la Tarea 1.
2. **Fluido con agua o lava encima:** su superficie es un bloque entero
   (altura 1) y no dibuja cara superior. Prueba en la Tarea 1.
3. **Agua contra lava:** se dibujan las dos caras, porque son fluidos
   distintos. Prueba en la Tarea 1.
4. **Cámara dentro del agua o mirando a través de dos capas de cristal
   tintado:** el orden atrás→adelante da el color compuesto correcto. Prueba
   en la Tarea 2 con un raster de CPU.
5. **Resource pack sin `render_type` y textura semitransparente:** se mide el
   alfa y se clasifica como translúcida. Prueba en la Tarea 1.

---

### Tarea 1: mallador de fluidos y capas de render — **terra**

**Archivos:**

- Crear: `crates/cantera-core/src/model/fluid.rs`.
- Modificar:
  - `model/mod.rs`
  - `model/bake.rs`
  - `model/json.rs` (`render_type`)
  - `model/cache.rs` (medir alfa de texturas)

**Interfaces:**

- **Produce:**
  - `pub enum RenderLayer { Solid, Cutout, Translucent }`.
  - `BakedQuad.layer: RenderLayer`, nuevo campo. Se elige así:
    1. `render_type` del modelo (`minecraft:translucent` / `cutout` /
       `cutout_mipped` / `solid`; también sin prefijo).
    2. Si no hay `render_type`, se mide la textura:
       - si algún píxel tiene alfa en 1..=254 → `Translucent`;
       - si algún píxel tiene alfa 0 → `Cutout`;
       - si no → `Solid`.
    3. La medición se cachea por textura en `BakedCache`.
  - `pub enum Fluid { Water, Lava }`.
  - `pub fn fluid_of(state: &str) -> Option<(Fluid, u8 /*level*/)>`. Devuelve
    `water`/`lava` con su `level`, y `Water, 0` para cualquier estado con
    `waterlogged=true`. También cubre los bloques siempre anegados del juego:
    `kelp`, `kelp_plant`, `seagrass`, `tall_seagrass` y `bubble_column`.
  - `pub fn mesh_fluid(fluid: Fluid, level: u8, neighbor: impl Fn(IVec3) -> Option<(Fluid, u8, bool /*solid*/)>) -> Vec<BakedQuad>`:
    - **Altura de cada esquina:** se promedian las 4 celdas que la tocan,
      como `FluidRenderer` del juego. La altura de una celda es
      `(8 - level) / 9` (nivel ≥ 8 = cayendo = altura 1). Si hay un fluido
      igual encima, la altura es 1.
    - **Cara superior:**
      - se divide en 2 triángulos (quad con 4 alturas);
      - si las esquinas difieren, usa `*_flow` girado según el gradiente;
      - si no difieren, usa `*_still`.
    - **Caras laterales:** solo hacia vecinos que no son el mismo fluido ni
      sólidos opacos.
    - **Tinte:** `tint: Some(0)` en el agua, para el tinte de bioma por
      defecto `0x3F76E4`.
    - **Capas:** agua → `Translucent`, lava → `Solid`.

- [x] **Paso 1: pruebas que fallan:**
  - `source_block_height_is_8_over_9`
  - `falling_water_full_height`
  - `corner_height_averages_neighbors` (valores escritos)
  - `water_above_hides_top_face` (punto 2)
  - `same_fluid_hides_shared_side`
  - `water_next_to_lava_draws_both` (punto 3)
  - `waterlogged_counts_as_source` (punto 1)
  - `kelp_is_water`
  - `flow_texture_when_sloped`
  - `water_tinted_lava_not`
  - `render_type_parsed_with_and_without_prefix`
  - `alpha_measured_when_no_render_type` (punto 5)
  - `ice_and_stained_glass_translucent`, `leaves_cutout`, `stone_solid`
    (con texturas sintéticas)
  - proptest `fluid_quads_in_cell`: nivel y vecinos aleatorios; todo vértice
    en [0,1]³ y alturas en [0,1].
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt/clippy/test
  en verde.
- [ ] **Paso 3:** commit
  `feat(core): fluid mesher, waterlogging and render layers`.

### Tarea 2: pasada translúcida en la GUI y en el render — **terra**

**Archivos:**

- GUI:
  - `crates/cantera-gui/src/view/mesher.rs`
  - `view/render.rs`
  - `view/atlas.rs` (quitar el truco de agua opaca)
- Render: `crates/cantera-render/src/{mesh,raster,gpu,look}.rs`

**Comportamiento:**

- **Mallador de la GUI:**
  - llama a `mesh_fluid` para cada celda con `fluid_of`; en un bloque
    `waterlogged`, además de su modelo;
  - reparte los quads en dos buffers por sección: opaco + cutout, y
    translúcido;
  - el greedy meshing sigue igual para cubos opacos completos.
- **Render de la GUI:**
  1. pasada opaca (igual que ahora);
  2. pasada translúcida con `ALPHA_BLENDING`, `depth_write: false` y
     `depth_compare: LessEqual`.
  - Las secciones se ordenan por distancia (de lejos a cerca). Los índices
    del buffer translúcido de una sección se reordenan por centroide solo
    cuando la cámara entra en otra sección. No se reordena cada frame.
- **Atlas:** el agua deja de ser opaca. Se respeta el alfa de la textura.
- **`cantera-render`:**
  - usa el mismo mallador de fluidos;
  - su translucidez actual (`look.rs` alfa) toma `RenderLayer` y el alfa de
    la textura;
  - ya no usa la tabla escrita a mano, salvo como respaldo sin `.jar`.

- [x] **Paso 1: pruebas que fallan:**
  - GUI:
    - `mesher_splits_translucent_buffer`
    - `waterlogged_stairs_emit_water`
    - `translucent_sections_sorted_far_to_near`
    - `resort_only_on_section_change`
  - Render (raster CPU):
    - `two_stained_glass_layers_compose_back_to_front`: píxel esperado
      calculado en la prueba (punto 4);
    - `camera_inside_water_sees_tinted`;
    - `ocean_surface_not_opaque`.
  - Atlas: `water_tile_keeps_alpha` (reemplaza a
    `water_tile_is_blue_and_opaque_even_with_transparent_source`).
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt/clippy/test
  en verde.
- [ ] **Paso 3:** commit
  `feat(gui,render): translucent pass with sorted sections and real fluids`.

### Tarea 3: mediciones y cobertura con `.jar` real — **[x] luna**

**Archivos:**

- Crear: `crates/cantera-world/benches/ocean_frame.rs` (o un modo del
  procedimiento de medición GUI).
- Modificar:
  - el doc de medición;
  - `docs/proximos-pasos/pendientes-y-mejoras.md`;
  - `crates/cantera-core/tests/all_blocks.rs` (añadir prueba).

- [x] **Paso 1:** añadir una prueba `#[ignore]` con `CANTERA_TEST_JAR`,
  `every_translucent_block_classified`. Con el `.jar` real, estos estados
  deben dar `Translucent`:
  - `water`
  - `ice`
  - los 16 `*_stained_glass` y sus `*_pane`
  - `slime_block`
  - `honey_block`
  - `nether_portal`
  - `tinted_glass` → `Translucent` o `Cutout` según el `.jar`; se acepta
    cualquiera y se imprime.
- [x] **Paso 2:** correr la medición `ocean_frame` y repetir las mediciones
  globales:
  - frame GUI (DamagedHelmet);
  - `big_world`;
  - latencia de recarga.

  Anotar los valores. Si falta el `.glb` o no hay GUI interactiva, registrar el
  bench reproducible sin ventana y dejar pendiente explícito el frame GUI real
  y su comparación ≤ 1,5× DamagedHelmet.
- [x] **Paso 3:** cerrar la tarea y registrar resultados en
  `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md` y
  `docs/proximos-pasos/pendientes-y-mejoras.md`. El frame GUI real y la
  latencia de recarga quedan identificados como pendientes por falta del
  modelo `.glb` y de `CANTERA_TEST_PYTHON`. No se creó commit, por instrucción.

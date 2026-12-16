# Todos los bloques: sub-plan 2, bloques de entidad fieles

> **Para quien ejecute:** **Codex CLI** implementa cada tarea con el modelo
> indicado: `codex exec -m gpt-6-luna …` o `codex exec -m gpt-6.1-terra …`.
> Pasa siempre `-m` explícito y `-s workspace-write`. **No hay red:** usa
> `cargo --offline` y solo crates que ya estén en `Cargo.lock`.
> **No hay agentes revisores:** la garantía son las pruebas.
> Claude revisa el diff por encima, corre fmt, clippy y test, y hace un commit
> por tarea en `main`.

**Objetivo:** dibujar con fidelidad al juego los bloques que Minecraft pinta
con código:
- cofres
- camas
- carteles con su texto
- estandartes con sus capas
- cabezas con skin
- shulkers, campana, *decorated pot*, conduit, libro de atril
- cualquier otro bloque `builtin/entity`

Deben verse así en el visor de la GUI y en `cantera-render`, sin perder
rendimiento.

**Arquitectura:** `cantera-core/src/entity_model/` produce el mismo
`BakedModel` que el horneador. Lo construye con cajas al estilo `ModelPart`
del juego: una caja con origen UV en una textura de entidad.

Los datos variables los lee `EntityData` desde el NBT del bloque: texto,
patrones, skin y sherds. Esos datos generan texturas dinámicas: un cartel con
texto o un estandarte compuesto se rasterizan una vez a RGBA. Cada textura se
registra con un nombre sintético `cantera:dyn/<hash>` en un
`DynamicTextures` compartido.

La caché se indexa por `(estado, hash de EntityData)`.

**Tecnologías:** Rust 2021, fastnbt e image (ya en `cantera-core`), glam,
rustc-hash, proptest.

**Spec:** `docs/superpowers/specs/2026-12-15-todos-los-bloques-design.md`,
sección 3.
**Depende de:** el sub-plan 1 completo (`BakedCache`, quads libres en la GUI y
en el render).

## Restricciones globales

- Nada de Mojang en el repo. Las texturas de entidad de las pruebas son PNG
  sintéticos escritos a mano con `assets::png` y `fake_jar`.
- Rendimiento:
  - frame GUI ≤ 3,81 ms
  - `big_world` ≤ 1,96 s y ≤ 86 MB
  - latencia de recarga ≤ +5 % (`pueblo` 33, `ciudad` 95, `terreno` 500 ms)
  - Un mundo con 10 000 carteles distintos no supera +15 % del tiempo de
    mallado del mismo mundo con piedra (bench nuevo `signs_heavy`).
- Un bloque de entidad sin textura en el `.jar` o con NBT corrupto no falla:
  avisa una vez y dibuja la caja de partícula.
- Determinismo: el mismo estado y el mismo NBT dan siempre los mismos quads y
  los mismos píxeles de textura dinámica.
- Cada tarea termina con todo esto en verde:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`
  - `cargo test --workspace --offline`
- Commits convencionales con la línea
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Las pruebas con `.jar` real son `#[ignore]` y usan `CANTERA_TEST_JAR`.

## Puntos a vigilar

1. **Cofre doble partido por una frontera de sección o de chunk:** la mitad
   izquierda y la derecha usan cada una su textura (`*_left`/`*_right`) y se
   dibujan en su propia celda. Prueba en la Tarea 2.
2. **Cartel con texto vacío, solo espacios o caracteres fuera de ASCII**
   (acentos, emoji): sin pánico. Los glifos que faltan se dibujan con el de
   `?`. Dos carteles con el mismo texto comparten textura. Prueba en la
   Tarea 3.
3. **Estandarte con más de 16 patrones o un patrón desconocido de una versión
   futura:** se dibujan los primeros 16 y el desconocido se ignora con un
   aviso. Prueba en la Tarea 4.
4. **Cabeza de jugador con skin no cacheada, `profile` malformado o skin de
   64×32 (formato antiguo):** se usa Steve, o la skin de 64×32 se lee bien.
   Prueba en la Tarea 5.
5. **Bloque de entidad nuevo en un `.jar` futuro sin modelo Rust:** se dibuja
   con su caja de partícula y aparece en la lista de la prueba
   `entity_blocks_without_rust_model`. Tareas 1 y 7.

---

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/cantera-core/src/entity_model/mod.rs` (nuevo) | `EntityData`, `entity_kind`, `bake_entity`, registro por bloque |
| `crates/cantera-core/src/entity_model/part.rs` (nuevo) | `Cuboid` con UV de caja estilo `ModelPart`, transformaciones |
| `crates/cantera-core/src/entity_model/dynamic.rs` (nuevo) | `DynamicTextures`: nombre sintético → RGBA, con caché |
| `crates/cantera-core/src/entity_model/{chest,bed,shulker,bell,conduit,book}.rs` (nuevos) | modelos simples |
| `crates/cantera-core/src/entity_model/sign.rs` (nuevo) | carteles y texto (fuente del `.jar`) |
| `crates/cantera-core/src/entity_model/banner.rs` (nuevo) | estandartes y capas |
| `crates/cantera-core/src/entity_model/{skull,pot}.rs` (nuevos) | cabezas con skin y *decorated pot* |
| `crates/cantera-core/src/model/cache.rs` | `get_entity`, detección `EntityRendered` |
| `crates/cantera-gui/src/view/{mesher,atlas}.rs`, `jobs.rs` | pasar NBT por posición; texturas dinámicas en el atlas |
| `crates/cantera-render/src/{mesh,raster,gpu}.rs` | lo mismo en el render |

---

### Tarea 1: infraestructura de entidades: **terra**

**Archivos:** crear `entity_model/{mod,part,dynamic}.rs`. Modificar
`model/mod.rs`, `model/cache.rs` y `lib.rs`.

**Interfaces que produce:**
- `pub struct EntityData`, con `Hash + Eq + Clone + Default`. Campos:
  - `text_front: [String; 4]`, `text_back: [String; 4]`
  - `color_front: Option<String>`, `color_back: Option<String>`
  - `glow_front: bool`, `glow_back: bool`
  - `patterns: Vec<(String, String)>`, como (patrón, color)
  - `base_color: Option<String>`
  - `skin: Option<String>`, una URL o un hash de la textura del `profile`
  - `sherds: [Option<String>; 4]`
  - `custom_name: Option<String>`
- `impl EntityData { pub fn from_nbt(v: &fastnbt::Value, data_version: i32) -> Self }`.
  Lee los formatos anteriores y posteriores a `COMPONENTS` (3837) y a
  `NBT_TEXT` (4325), igual que `cantera-world/src/entities.rs`. Los campos que
  falten quedan en su valor por defecto.
- `pub fn entity_kind(state: &str) -> Option<EntityKind>` es el registro
  estático por id. `EntityKind` tiene estas variantes:
  `Chest`, `Bed`, `Sign`, `HangingSign`, `Banner`, `Skull`, `Shulker`,
  `Bell`, `Conduit`, `Lectern`, `EnchantingTable`, `DecoratedPot`.
  Las tareas 2 a 5 añaden las suyas.
- `BakedCache::get_entity(&self, state: &str, data: &EntityData) -> Arc<BakedModel>`.
  La clave es `(state, fxhash(data))`. Para `EntityData::default()` el
  resultado es el mismo que da `get(state, 0)` con el modelo Rust.
- `BakedCache::is_entity_rendered(&self, state) -> bool` vale `true` si el
  modelo resuelve a `builtin/entity` o no tiene elementos pero sí textura
  `particle`.
- `BakedCache::dynamic(&self) -> &DynamicTextures`.
  `DynamicTextures::get(&self, name: &str) -> Option<Arc<RgbaImage>>`.
  `DynamicTextures::insert(&self, key_hash: u64, img: RgbaImage) -> Arc<str>`
  devuelve `cantera:dyn/<hash hex>`.
- `part::Cuboid { origin: Vec3, size: Vec3, uv: (u32, u32), inflate: f32, mirror: bool }`.
  - `fn quads(&self, texture: &Arc<str>, tex_size: (u32, u32), transform: Mat4) -> Vec<BakedQuad>`
    genera 6 caras con la distribución de UV de caja del juego:
    `[u+d, v]` arriba, `[u+d+w, v]` abajo, y en la fila `v+d` el orden
    este, norte, oeste, sur.
  - Las unidades son píxeles de modelo de entidad (1/16 de bloque).
  - `transform` incluye el giro de `facing`/`rotation` del estado.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - `cuboid_box_uv_matches_game_layout`: una caja de 2×3×4 con `uv=(0,0)` en
    una textura de 64×64 da UV exactas en las 6 caras. Valores escritos en la
    prueba.
  - `cuboid_mirror_flips_u`.
  - `cuboid_inflate_grows_symmetrically`.
  - `entity_data_from_nbt_old_and_new_formats`: cartel 1.20 (JSON) y cartel
    1.21.5 (NBT); estandarte 1.20 (`Pattern`/`Color`) y 1.20.5
    (`pattern`/`color`).
  - `entity_data_hash_stable`: dos `from_nbt` del mismo valor dan el mismo
    hash.
  - `get_entity_caches_by_data`: el mismo estado con datos distintos da dos
    modelos; con los mismos datos, un solo horneado.
  - `builtin_without_rust_model_uses_particle_box`: aviso una vez, caja con la
    textura `particle`.
  - `dynamic_texture_roundtrip`.
  - proptest `entity_quads_stay_in_cell`: estado de entidad aleatorio con
    `facing`/`rotation` aleatorios; todos los quads quedan dentro de
    `[-0.5, 1.5]`. Las cabezas y las camas pueden salirse un poco.
- [x] **Paso 2:** comprobar que fallan.
- [x] **Paso 3:** implementar.
- [x] **Paso 4:** fmt, clippy y test en verde. Commit
  `feat(core): entity model infrastructure with box-uv cuboids and dynamic textures`.

### Tarea 2: cofres, camas, shulkers, campana, conduit, libros: **luna**

**Archivos:** crear
`entity_model/{chest,bed,shulker,bell,conduit,book}.rs`.

**Interfaces que consume:** `Cuboid`, `EntityKind`, `get_entity`.

Las geometrías y los orígenes UV se copian del juego:

| Bloque | Geometría |
|---|---|
| Cofre | cuerpo 14×10×14 en `uv (0,19)`, tapa 14×5×14 en `(0,0)`, cerrojo 2×4×1 en `(0,0)` |
| Cofre doble | 15 de ancho por mitad; texturas `entity/chest/{normal,trapped,ender,copper*}{,_left,_right}` |
| Cama | cabecera y pies 16×16×6, patas 3×3×3; textura `entity/bed/<color>` |
| Shulker | base 16×8×16 y tapa 16×12×16; `entity/shulker/shulker_<color>` y `shulker` sin color |
| Campana | cuerpo 6×7×6 + 8×2×8 en `entity/bell/bell_body`; el soporte viene del JSON |
| Conduit | caparazón 6×6×6 cerrado en `entity/conduit/base` |
| Libro de atril y de mesa de encantamientos | `entity/enchanting_table_book`, abierto |

Todo modelo se orienta por `facing` y, en los dobles, por `type`.

Variantes de cobre del cofre: `copper`, `exposed`, `weathered`, `oxidized` y
sus versiones `waxed_` comparten textura.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - Por cada bloque:
    - un snapshot con número de quads y caja envolvente (escrita en la prueba)
    - todas las texturas con el prefijo esperado
    - el giro por `facing` mueve la caja como se espera: cofre norte frente a
      sur
  - `double_chest_halves_use_left_right_textures`: es el punto a vigilar 1.
  - `bed_head_and_foot_differ`.
  - `all_17_shulker_colors`.
  - `copper_chest_variants_map_to_texture`.
  - `every_dye_bed_has_texture_name`.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt, clippy y test
  en verde.
- [x] **Paso 3:** commit `feat(core): chest, bed, shulker, bell, conduit and book entity models`.

### Tarea 3: carteles con texto: **terra**

**Archivos:** crear `entity_model/sign.rs`. Modificar
`entity_model/dynamic.rs`.

**Interfaces que produce:**
- `pub struct Font`, con `fn load(layers) -> Font`.
  - Lee `assets/minecraft/font/default.json` y los proveedores `bitmap`
    (`ascii.png` y otros).
  - Mide el ancho de cada glifo por la última columna con alfa, como el juego.
  - Si falta la fuente, usa una de respaldo de 5×7 incluida en el código.
- `fn render_sign_text(font, lines: &[String; 4], color, glow, size: (u32, u32)) -> RgbaImage`.
  Cada línea va centrada. La altura de línea es de 10 px de fuente. La
  textura dinámica tiene 4× la resolución del cartel.

Geometría, con la textura `entity/signs/<wood>` o `entity/signs/hanging/<wood>`:
- Cartel de pie: tabla 24×12×2 y palo 2×14×2, girado por `rotation` (0–15).
- Cartel de pared: solo la tabla, pegada a la pared por `facing`.
- Cartel colgante y colgante de pared: la geometría propia del juego, con
  cadenas según `attached`.
- El texto es un quad delante, y otro detrás si hay `text_back`, con la
  textura dinámica. Queda desplazado 0,01 hacia fuera para evitar z-fighting.

Maderas: todas las que el catálogo tenga como `*_sign`, `*_wall_sign`,
`*_hanging_sign` y `*_wall_hanging_sign`. La madera se deriva del id, así que
una madera nueva de un `.jar` futuro funciona sola.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - `glyph_width_from_alpha_column`: un `ascii.png` sintético da anchos
    conocidos.
  - `text_centered`.
  - `empty_text_has_no_text_quad`.
  - `non_ascii_falls_back_to_question_mark`: es el punto a vigilar 2.
  - `same_text_shares_dynamic_texture`.
  - `glow_text_has_outline`.
  - `dye_colors_match_game_rgb`: tabla de 16 colores escrita en la prueba.
  - `standing_rotation_16_steps`.
  - `hanging_sign_chains_follow_attached`.
  - `unknown_wood_derives_texture_from_id`.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt, clippy y test
  en verde.
- [x] **Paso 3:** commit `feat(core): signs with rasterized text from the client font`.

### Tarea 4: estandartes con capas: **terra**

**Archivos:** crear `entity_model/banner.rs`.

**Comportamiento:**
- **Geometría:**
  - Estandarte de pie: tela 20×40×1, palo 2×42×2 y barra 20×2×2, girado por
    `rotation`.
  - Estandarte de pared: tela y barra, según `facing`.
- **Textura compuesta:** se construye una textura dinámica de 64×64:
  1. Partir de `entity/banner_base`.
  2. Aplicar el color base: el id `<color>_banner` multiplicado por la máscara
     de `entity/banner/base`.
  3. Por cada patrón (como mucho 16), multiplicar el alfa de
     `entity/banner/<pattern>` por el RGB del tinte y mezclarlo.
- La geometría usa la textura compuesta.
- Un patrón desconocido se ignora con un aviso. Es el punto a vigilar 3.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - `base_color_tints_cloth`: el píxel de la tela tiene el RGB del tinte
    dentro de una tolerancia de 1.
  - `pattern_layers_in_order`: el último gana donde se solapan.
  - `more_than_16_patterns_truncates`.
  - `unknown_pattern_skipped_with_warning`.
  - `same_patterns_share_texture`.
  - `wall_banner_faces_facing`.
  - `standing_rotation_16_steps`.
  - `banner_pattern_names_cover_entities_table`: cada nombre de
    `BANNER_PATTERNS` de `cantera-world` mapea a una textura.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt, clippy y test
  en verde.
- [x] **Paso 3:** commit `feat(core): banners with layered dyed patterns`.

### Tarea 5: cabezas con skin y *decorated pot*: **luna**

**Archivos:** crear `entity_model/{skull,pot}.rs`.

**Cabezas:**
- Cabeza de 8×8×8 con `uv (0,0)` y una capa de sombrero inflada 0,25 en
  `(32,0)`.
- La de dragón y la de piglin tienen su geometría propia.
- La de pie se gira por `rotation`; la de pared, por `facing`.
- Texturas:

  | Cabeza | Textura |
  |---|---|
  | esqueleto | `entity/skeleton/skeleton` |
  | wither | `entity/skeleton/wither_skeleton` |
  | zombi | `entity/zombie/zombie` |
  | creeper | `entity/creeper/creeper` |
  | dragón | `entity/enderdragon/dragon` |
  | piglin | `entity/piglin/piglin` |
  | jugador | skin, o `entity/player/wide/steve` |

- **Skin del jugador:**
  - Se busca en `<data-dir>/skins/<sha1 de la URL>.png`, dentro de la
    carpeta de datos de cantera. Se lee con `catalog`.
  - Si no está, se usa Steve. Nunca hay descarga.
  - Una skin de 64×32 se lee con la misma geometría de cabeza.

***Decorated pot*:**
- Cuello y cuerpo de 14×16×14, en `entity/decorated_pot/decorated_pot_base`.
- Cada lado usa `entity/decorated_pot/<sherd>_pottery_pattern`, o
  `decorated_pot_side` si no hay sherd.
- El orden de los sherds es atrás, izquierda, derecha y frente, como en el
  juego.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - `skull_variants_textures`.
  - `player_head_cached_skin_used`.
  - `player_head_missing_skin_is_steve`: es el punto a vigilar 4.
  - `legacy_64x32_skin_ok`.
  - `malformed_profile_is_steve`.
  - `wall_skull_offset_by_facing`.
  - `pot_sherds_order`.
  - `pot_without_sherds_uses_side`.
  - `unknown_sherd_falls_back_to_side`.
- [x] **Paso 2:** comprobar que fallan, implementar y dejar fmt, clippy y test
  en verde.
- [x] **Paso 3:** commit `feat(core): skulls with cached skins and decorated pots`.

### Tarea 6: integración en la GUI y en el render: **terra**

**Archivos:**
- `crates/cantera-gui/src/view/{mesher,atlas}.rs`
- `crates/cantera-gui/src/jobs.rs`
- `crates/cantera-render/src/{mesh,raster,gpu}.rs`
- `crates/cantera-world/src/entities.rs`, con un accesor por sección si hace
  falta
- un bench nuevo, `crates/cantera-world/benches/signs_heavy.rs`

**Comportamiento:**
- El mallador recibe las entidades de la sección: el `World::entities`
  filtrado por la caja de la sección. Para cada bloque con `entity_kind`
  usa `get_entity(state, &EntityData::from_nbt(nbt, dv))`; si no hay NBT, usa
  `get_entity(state, &EntityData::default())`.
- El atlas de la GUI y el de `cantera-render` aceptan texturas de entidad de
  cualquier tamaño, como 64×64 o 128×64. Las UV del quad se remapean al
  rectángulo del atlas.
- El atlas acepta nombres `cantera:dyn/*` pidiéndolos a
  `BakedCache::dynamic()`.
- Si el atlas se llena, se reconstruye más grande. Nunca deja una textura
  sin poner.
- Mallar un bloque de entidad sin NBT no debe costar más que un bloque
  horneado normal: el `EntityData` vacío se cachea.

- [x] **Paso 1: escribir las pruebas que fallan.**
  - GUI, en `test_support.rs`:
    - `section_with_sign_meshes_text_quad`
    - `atlas_accepts_entity_and_dynamic_textures`
    - `atlas_grows_when_full`
    - `chest_across_section_border`: el punto a vigilar 1, en el visor.
  - Render: `render_scene_with_entities_matches_counts`, sin GPU usando
    `raster`.
  - Bench `signs_heavy` con 10 000 carteles de texto distinto: ≤ +15 %
    frente a piedra.
- [x] **Paso 2:** implementar y medir:
  - frame GUI con DamagedHelmet
  - `big_world`
  - latencia de recarga

  Todo debe quedar dentro de los límites.
- [x] **Paso 3:** fmt, clippy y test en verde. Commit
  `feat(gui,render): draw block entities with dynamic textures`.

### Tarea 7: cobertura con `.jar` real y mediciones: **luna** — **hecha**

**Archivos:**
- crear `crates/cantera-core/tests/all_entities.rs`, con pruebas `#[ignore]`
- modificar el doc de medición y `docs/proximos-pasos/pendientes-y-mejoras.md`

- [x] **Paso 1: pruebas** con `CANTERA_TEST_JAR`:
  - `entity_blocks_without_rust_model`: recorre el catálogo; todo bloque con
    `is_entity_rendered` debe tener `entity_kind`. La lista de faltantes debe
    estar vacía. Es el punto a vigilar 5.
  - `every_entity_texture_resolves`: toda textura no dinámica de un modelo de
    entidad existe en el `.jar`.
  - `sample_nbt_bakes`: hornean sin pánico:
    - un cartel con texto
    - un estandarte con 6 patrones
    - una cabeza de jugador
    - un *pot* con 4 sherds
- [x] **Paso 2:** correr
  `cargo test --release -p cantera-core --test all_entities -- --ignored`
  en verde con el `.jar` local.
- [x] **Paso 3:** repetir las mediciones y anotarlas, incluidos `signs_heavy`
  y `blocks_showcase`.
- [x] **Paso 4:** commit `test: cover every block entity with a real client jar and record timings`.

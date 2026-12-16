# Todos los bloques del juego — diseño

Fecha: 2026-12-15. Estado: diseño aprobado en chat por ian.

## Objetivo

Que la GUI, los renders (`cantera-render` y el visor de `cantera-gui`), el
servidor MCP / API Python y el conversor 3D soporten **todos** los bloques de
Minecraft Java que cantera conoce (1198 hoy) y los que traigan versiones
futuras, sin sacar una nueva versión de cantera cuando el usuario tiene el
`.jar` del cliente nuevo.

**Éxito:**
- Cualquier bloque registrado se puede elegir en la GUI y usar desde
  Python/MCP con validación de estados.
- Cada bloque se dibuja con la forma y textura del cliente (modelos JSON) o,
  para los que el juego dibuja con código (entidades de bloque), con un modelo
  fiel en Rust. Agua, lava y `waterlogged` se dibujan como fluidos translúcidos.
- El conversor usa colores medidos del `.jar` para cualquier bloque cúbico,
  formas parciales en los bordes, color por cara y translúcidos ampliados.
- Un `.jar` de una versión más nueva añade sus bloques automáticamente.
- El rendimiento no empeora más de 5 % frente a las últimas mediciones.

## Decisiones de ian

| Tema | Decisión |
|---|---|
| Alcance | GUI + renders + MCP/Python + conversor |
| Versiones nuevas | Automático desde el `.jar` en tiempo de ejecución; tablas incluidas regeneradas en cada release como respaldo |
| Entidades de bloque | Fieles al juego (texto de carteles, capas de estandartes, cabezas con skin), sin perder rendimiento |
| Conversor | Colores auto del `.jar`, formas parciales en bordes, color por cara, translúcidos ampliados |
| Ejecución | Codex CLI: `gpt-6-luna` tareas normales, `gpt-6-terra` difíciles |
| Verificación | Muchas pruebas por tarea; sin agentes revisando agentes; Claude revisa el diff por encima |

## Situación actual (inventario 2026-12-15)

- `crates/cantera-core/data/block_states.json`: 1198 bloques con propiedades,
  incluido en el binario (`registry.rs:15`). Python/MCP validan contra él.
- `crates/cantera-core/data/blocks.json`: 292 bloques con color; es lo único
  que ofrecen la paleta del conversor y el selector de la GUI
  (`state.rs:509`, `app.rs:2404`).
- `shape.rs`: formas no cúbicas escritas a mano; lo demás cae en cubo
  (`shape.rs:402`, `view/mesher.rs:553`).
- `assets.rs`: lee blockstates y modelos del `.jar` solo para resolver
  texturas; reconoce unos pocos padres; en multipart usa solo la primera
  parte; no construye geometría desde `elements`.
- Agua: cubo opaco con `water_still` en la GUI; `waterlogged` no se dibuja.
- Carteles, estandartes y cabezas: cubos.
- No hay comando documentado para regenerar `block_states.json`.

## Referencia de rendimiento (criterios de aceptación)

| Medición | Último valor | Límite |
|---|---|---|
| Frame GUI, `DamagedHelmet.glb` tamaño 64, Intel UHD (procedimiento en `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`) | 3,63 ms | ≤ 3,81 ms |
| `big_world` (`cargo test --release -- --ignored`) | 43,7 M bloques en 1,87 s, 81,6 MB | ≤ 1,96 s, ≤ 86 MB |
| Latencia de recarga (mediana) | `pueblo` 33 ms, `ciudad` 95 ms, `terreno` 500 ms | ≤ +5 % cada una |

Se añade una medición nueva, `blocks_showcase` (todos los estados por
defecto de los 1198 bloques en una rejilla), para el horneado y el mallado.
Su primera corrida fija su propia línea base.

## Arquitectura

### 1. `BlockCatalog` (cantera-core, módulo nuevo `catalog.rs`)

Fuente única de verdad sobre los bloques en tiempo de ejecución.

- Construye la unión de la tabla incluida (`block_states.json` + `blocks.json`)
  y lo que hay en los `.jar`/paquetes del usuario (`assets/minecraft/blockstates/*`
  para nombres y propiedades), usando `build_registry` existente.
- Cada bloque lleva `source: Bundled | Jar | Both` y la versión en que
  aparece.
- Un `OnceLock` global `BlockCatalog::active()` que por defecto es la tabla
  incluida; la GUI, la CLI y Python lo sustituyen al conocer los `.jar`
  (`BlockCatalog::install(jars, packs)`).
- `BlockRegistry::bundled()` sigue existiendo; la validación de
  `cantera-world/src/block.rs` pasa a consultar `BlockCatalog::active()`.
- `cantera blocks refresh --jar … [--jar …]` regenera **ambos** JSON
  (`block_states.json`, `blocks.json`) de forma determinista (orden estable);
  documentado en `README` y en `version.rs`.

### 2. Horneador de modelos (cantera-core, módulo nuevo `model/`)

- `model/json.rs`: tipos serde de blockstate (`variants` con claves de
  propiedades, listas ponderadas, `multipart` con `when` incluidos `OR`/`AND`)
  y de modelo (`parent`, `textures`, `elements` con `from`/`to`, `rotation`
  con `origin`/`axis`/`angle`/`rescale`, `faces` con `uv`, `rotation`,
  `cullface`, `tintindex`; `ambientocclusion`).
- `model/resolve.rs`: dado un estado completo, elige variantes/partes (la
  variante ponderada se elige de forma determinista por posición, como el
  juego por semilla), sigue `parent` (límite 16, con detección de ciclos) y
  resuelve alias de texturas.
- `model/bake.rs`: transforma elementos a `BakedQuad { pos: [[f32;3];4],
  uv: [[f32;2];4], texture: TextureId, tint: Option<u8>, cull: Option<Face>,
  shade: bool }`, aplicando rotación de elemento, `x`/`y` del blockstate y
  `uvlock`. Marca por cara si el bloque tapa la cara completa del vecino
  (`occludes: [bool; 6]`) y si es un cubo completo opaco (`full_cube`).
- `model/cache.rs`: `BakedCache` indexado por estado internado
  (`StateId(u32)`), horneado perezoso y en paralelo (rayon) la primera vez,
  compartido con `Arc`. Los estados con caras de cubo completo usan el camino
  de *greedy meshing* actual; solo los quads restantes pasan por el camino
  nuevo, para no perder rendimiento.
- Sin `.jar`: respaldo a `shape.rs` (sin cambios funcionales), y color plano.

### 3. Bloques de entidad (cantera-core, módulo nuevo `entity_model/`)

Modelos en Rust que producen `BakedQuad` en el mismo formato, con texturas
de `assets/minecraft/textures/entity/...` del `.jar`:

- cofres (simple, doble izquierda/derecha, ender, trampa, cobre), camas (16
  colores, cabecera/pies), carteles (normales, colgantes, de pared, todas las
  maderas) con **texto del NBT** rasterizado con la fuente del `.jar`
  (`assets/minecraft/font`, `textures/font/ascii.png`), estandartes con
  **capas de patrones** del NBT (texturas `entity/banner/*` teñidas), cabezas
  y cráneos (incluida la de jugador si el NBT trae una skin en caché local;
  si no, Steve), cajas de shulker (17), campana, *decorated pot* (con sherds),
  conduit, cofre de *trial/vault* si aplica, libro de atril y cualquier otro
  bloque con `"model"` vacío/`builtin/entity`.
- La lista de bloques de entidad se detecta del `.jar`: un bloque cuyo modelo
  resuelve a `builtin/entity` o sin elementos y con textura de partícula se
  marca `EntityRendered`. Un bloque así sin modelo Rust se dibuja con su caja
  de partícula y se lista en un test que falla si crece (para enterarse de
  bloques nuevos de este tipo).
- Rendimiento: el horneado depende del estado **y** de un hash del NBT
  relevante (texto, patrones, skin); se cachea igual que los estados.

### 4. Fluidos y alfa

- `model/fluid.rs`: mallador de agua y lava: altura por `level` y vecinos
  (promedio de esquinas como el juego), cara superior inclinada, caras
  ocultas entre fluidos iguales, texturas `water_still`/`water_flow`/
  `lava_still`/`lava_flow` (primer fotograma), tinte de agua por defecto.
- `waterlogged=true` añade el fluido de agua en la celda del bloque.
- GUI: pasada translúcida ordenada por sección (de atrás hacia adelante) con
  mezcla alfa; `cantera-render` ya tiene translucidez y se adapta al
  mallador nuevo.

### 5. GUI y MCP / Python

- GUI: el buscador y el selector de reemplazo usan `BlockCatalog::active()`
  (los 1198 + los del `.jar`), agrupados por familia (piedras, maderas,
  plantas, redstone, decoración, entidades, fluidos) con miniatura del
  modelo horneado (render a textura pequeña, cacheado). Editor de
  propiedades del estado (desplegables con los valores válidos).
- Python: `block_info`/`find_blocks` sobre el catálogo activo, con `source`
  y `added`; `cantera.use_client(jar=..., packs=...)` instala el catálogo.
- MCP (`mcp.py`): herramienta `blocks` (buscar por texto/familia, devolver
  estados válidos), errores que sugieren nombres cercanos, y `render`
  usando el horneador. El guía `AGENTS.md`/`guide()` lo documenta.

### 6. Conversor 3D

- Colores: `colorgen` mide el color promedio **por cara** del modelo
  horneado (no solo de cubos con padres conocidos), para cualquier bloque
  cúbico opaco del catálogo, incluidos los de `.jar` nuevos. Resultado en
  memoria; `blocks.json` sigue siendo el respaldo sin `.jar`.
- Color por cara: el emparejador recibe, por vóxel, qué caras quedan
  expuestas y elige el bloque (y su orientación: `axis`, `facing`) que mejor
  aproxima el color de cada cara expuesta.
- Formas parciales: `slopes.rs` se amplía de losas/escaleras a muros,
  paneles, alfombras, trampillas, capas de nieve, vallas y placas, usando
  las cajas del modelo horneado para medir cuánto cubre cada candidato.
- Translúcidos: `--alpha` acepta cualquier bloque con píxeles
  semitransparentes en su textura (hielo, slime, miel, cristales tintados),
  midiendo su opacidad real; la selección minimiza distancia de color más
  `0.5 ×` la diferencia entre alfa de muestra y opacidad del bloque. Los
  bloques `cutout`, como hojas, no son candidatos. Sin `.jar` se conserva la
  lista fija de cristales.

### 7. Manejo de errores

- Modelo o textura ausente/corrupto: se registra una vez por bloque
  (`Report::warn`) y se usa el respaldo (forma de `shape.rs`, color plano).
  Nunca falla la carga entera por un bloque.
- Ciclos de `parent` o cadenas > 16: respaldo y aviso.
- Bloque desconocido en Python/MCP: error con hasta 5 sugerencias.

## Pruebas (sin revisiones de agentes; muchas pruebas)

- Unitarias por módulo: parseo de blockstate/modelo (casos reales copiados
  como fixtures pequeños escritos a mano, sin assets de Mojang en el repo),
  rotaciones, `uvlock`, `multipart` con `OR`, ciclos de `parent`.
- Propiedad (proptest): todo quad horneado queda dentro de la celda
  (con rotación `rescale` incluida), uv en [0,16], normales unitarias;
  hornear dos veces da lo mismo.
- Cobertura total con `.jar` real (pruebas `#[ignore]` que usan
  `CANTERA_TEST_JAR`): los 1198 bloques × todos sus estados hornean sin
  pánico; ningún bloque no cúbico cae a cubo; lista fija de `EntityRendered`
  sin modelo Rust vacía.
- Golden images: `cantera-render` de una escena por familia comparada
  contra PNG de referencia con tolerancia, generadas desde el `.jar` local.
- GUI: pruebas existentes de `test_support.rs` + nuevas de selector y
  editor de propiedades.
- Python/MCP: pruebas de `blocks`, sugerencias y catálogo del `.jar`.
- Conversor: pruebas de color por cara y parciales en mallas sintéticas.
- Rendimiento: las mediciones de la tabla de arriba se repiten al final de
  cada sub-plan y se anotan en el doc de medición.

## División en sub-planes

1. **Catálogo + horneador + render** (este primero; base de todo).
2. **Bloques de entidad** fieles.
3. **Fluidos y alfa en la GUI.**
4. **GUI y MCP/Python** sobre el catálogo completo.
5. **Conversor** (colores del `.jar`, por cara, parciales, translúcidos).

Cada sub-plan tiene su plan en `docs/superpowers/plans/` y se entrega
funcionando por sí solo.

## Fuera de alcance

- Animación de texturas (se usa el primer fotograma, como hoy).
- Iluminación por bloque / luz de antorchas.
- Bedrock (sigue con su tabla actual).
- Entidades que no son bloques (mobs, marcos de ítem, armaduras).

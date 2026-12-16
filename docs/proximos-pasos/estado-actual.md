# Estado actual de `cantera` (2026-12-16)

Foto del proyecto al cerrar la sesión del 2026-12-16, sobre `main` en `9bfe6b9`. Ninguna tarea está a medias en el código. Lo que falta es medir, un retroceso de rendimiento en el conversor y la validación visual final.

## Resumen

| Bloque de trabajo | Pasos hechos | Tareas cerradas | Estado |
|---|---:|---:|---|
| Sub-plan 1 — catálogo, horneador, render | 37 / 40 | 6 / 8 | Código hecho; faltan validación visual y mediciones |
| Sub-plan 2 — entidades de bloque | 23 / 23 | 7 / 7 | **Cerrado** |
| Sub-plan 3 — fluidos y alfa | 9 / 9 | 3 / 3 | **Cerrado** (con un límite aún sin comparar, ver abajo) |
| Sub-plan 4 — GUI y MCP | 8 / 9 | 2 / 3 | Código hecho; falta medir el selector abierto |
| Sub-plan 5 — conversor 3D | 15 / 17 | 4 / 5 | Código hecho; **retroceso de rendimiento sin arreglar** |
| **Total "todos los bloques"** | **92 / 98 (94 %)** | **22 / 26** | |
| Backlog `pendientes-y-mejoras.md` (secciones 1 y 2) | todo marcado | — | Sin ideas abiertas; solo la nota "pendiente común de cierre" |

Las funciones están completas. De los 6 pasos abiertos, 5 son mediciones o la comprobación visual. El sexto exige que el conversor no se haga más lento, y hoy no se cumple.

## Lo que falta, por orden

### 1. Retroceso del conversor (sub-plan 5) — único fallo real

- **Límite:** `convert local/real/DamagedHelmet.glb --size 128` debe tardar como mucho un 10 % más que antes del sub-plan 5.
- **Medición** (release, proceso completo, 7 corridas tras 1 en frío, mediana):

  | binario | 128 | 256 |
  |---|---:|---:|
  | `7ba6c00~1` (base del sub-plan 5) | 285–289 ms | 609 ms |
  | `7ba6c00` "sample colors per face direction" | 315 ms | 754 ms |
  | `e8558b1`, `b513d18`, HEAD | 315–325 ms | 750–790 ms |

  A 128 queda en +9 a +12 %, justo en el límite o pasado. A 256 queda en +24 a +30 %.
- **Causa** (confirmada por bisección): todo el retroceso viene de `7ba6c00`. En ese commit `CellColor` (`crates/cantera-core/src/sample.rs`) pasó de ~44 a ~140 bytes, por los campos `face_sum: [[u32;3];6]` y `face_n: [u32;6]`. El mapa de superficie `HashMap<UVec3, CellColor>` mueve esos bytes en cada inserción, fusión y recorrido, aunque nadie vaya a leerlos. Los commits posteriores no suman nada medible.
- **Arreglo diseñado, sin implementar:** sacar los cubos por cara a un mapa aparte (`FaceBuckets`/`FaceMap`) que solo se rellene cuando sirve, con un flag `faces` en `ModelParams` y en la clave de caché:
  - `faces = --slopes || la paleta tiene colores por cara`;
  - `grid.rs` (unos `:170-190`) y `slopes.rs` (unos `:274`) leen los cubos del mapa nuevo;
  - la salida debe quedar idéntica.

  El encargo completo está en `.superpowers/sdd/2026-12-16-todos-los-bloques-cierre/convert-perf4-brief.md`, con el contexto en `convert-perf3-brief.md`.
- **Intentos:** cuatro con Codex terra. Ninguno aplicó el arreglo: los tres primeros abandonaron tras explorar y el cuarto se detuvo a petición del usuario antes de editar nada.
- **Comparar contra:** `target/bench-out/cantera_7ba6c00_1.exe`. La tabla de colores del jar 26.2 está en `target/bench-out/colors26.json`.

### 2. Cambios sin commit en el árbol de trabajo (se dejaron tal cual)

| Archivo | Qué es | Qué hacer |
|---|---|---|
| `crates/cantera-core/src/matching.rs` | `nearest_faces` guarda un top-8 fijo en vez de ordenar toda la paleta. Cambio correcto, de terra. | Conservar. Pasar fmt/clippy/test y hacer commit junto con el arreglo del punto 1. |
| `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md` | Sección "Conversor tras el sub-plan 5" con una **base equivocada** (`cad2b30~1`) y cifras de otra sesión. | **Sustituirla** por la base `7ba6c00~1`, la tabla de bisección de arriba, la causa, el arreglo y la tabla final. |

### 3. Mediciones pendientes

| Medición | Límite | Último dato | Estado |
|---|---|---|---|
| Frame de la GUI con DamagedHelmet | ≤ 3,81 ms | **2,00 ms** (esta sesión) | Cumple; falta anotarlo en el doc de medición |
| `big_world` | ≤ 1,96 s y ≤ 86 MB | 1,76 s / 81,6 MiB (tras el mallado texturizado) | Cumple; hay que repetirlo tras el arreglo del conversor (paso 3 del sub-plan 5) |
| `ocean_frame` frente al frame de DamagedHelmet | ≤ 1,5× | Agua/piedra 1,29× (medianas calientes) | Falta la comparación formal contra DamagedHelmet, que ya está en `local/real/` |
| Latencia de recarga | ≤ +5 % | — | Sin medir. Necesita `CANTERA_TEST_PYTHON=.venv/Scripts/python.exe` y las pruebas release de `cantera-gui/src/script/mod.rs` y `cantera-cli/tests/run.rs` |
| Frame con el selector de bloques abierto | ≤ 16 ms el peor frame, sin retroceso con el selector cerrado | — | Sin medir. No consta que haya un modo de medición; quizá haya que añadirlo |
| `convert_helmet` 128 | ≤ +10 % | +9 a +12 % | **No cumple** (punto 1) |
| `blocks_showcase` | dentro de los límites globales | el bench existe (`crates/cantera-world/benches/blocks_showcase.rs`) | Falta correrlo junto con las demás mediciones (paso 3 de la tarea 8 del sub-plan 1) |

Los procedimientos y las cifras anteriores están en `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`.

### 4. Validación visual con el `.jar` real (sub-plan 1, tarea 6, paso 4)

Hay que abrir la GUI con `local/26.2.jar` y DamagedHelmet y revisar a ojo escaleras, vallas, antorchas, plantas, agua, carteles y tintes de bioma. Los últimos commits corrigieron tintes, UVs y carteles (`48dd8b1`, `9bfe6b9`), pero falta la pasada final.

### 5. Cerrar la documentación

Cuando los puntos 1 a 4 estén hechos:

- marcar los pasos abiertos de los sub-planes 1, 4 y 5:
  - SP1 T6 pasos 4 y 5, SP1 T8 paso 3;
  - SP4 T2 paso 2;
  - SP5 T1 paso 1 y T5 paso 3;
- retirar la nota "Pendiente común de cierre" de `pendientes-y-mejoras.md` (sección 1.C);
- hacer commit.

### 6. Limpieza opcional

- **Worktrees viejos:**
  - `../cantera-base` (detached en `e8558b1`, solo para medir);
  - `../cantera-s1` (`s1-t8`) y `../cantera-s2` (`s2-p5`), ya integrados en `main`, sin commits propios;
  - `../cantera-wt` (`wip-phase5`) tiene **2 commits que no están en `main`**: revisarlos antes de borrarlo.
- **Artefactos de medición:** `target/bisect`, `target/bench-out` y `target/base`. Se pueden borrar después de cerrar el punto 1, no antes, porque contienen el binario base.

## Otros datos útiles

- **Tabla Bedrock:** 70,8 % de cobertura (`69cf387`).
- **Rendimiento texturizado** (`1a49b48`): piedra a tamaño 128 pasó de 28,3 s a 0,5 s; tamaño 256 termina sin quedarse sin memoria.
- **Verificación completa:** `cargo fmt --all --check && cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings && cargo test --workspace --offline -j 2`. Para la extensión Python: `.venv/Scripts/maturin develop --release -m crates/cantera-py/Cargo.toml` con `VIRTUAL_ENV=.venv`.
- **Uso del CLI:** `convert` no sobrescribe la salida sin `--force`, así que en las mediciones repetidas hay que usar un nombre nuevo en cada corrida. Los `.schem` pueden diferir en bytes solo por el orden de la paleta; para comparar, decodifica los bloques.

## Estimación de lo que queda

| Trabajo | Tamaño |
|---|---|
| Arreglo del conversor y sus pruebas | Mediano: ~5 archivos de `cantera-core` y quienes construyen `ModelParams` (CLI, GUI, Python) |
| Mediciones (recarga, océano, selector, `big_world`, `blocks_showcase`, conversor) | Corto si no aparecen fallos; el selector puede necesitar un modo de medición |
| Validación visual | Corto, si no aparecen defectos nuevos |
| Documentación y limpieza | Corto |

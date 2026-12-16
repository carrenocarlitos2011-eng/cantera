# Estado actual de `cantera` (2026-12-16)

Estado del cierre de "todos los bloques" sobre `main`. El mallado de
`cantera-render` recuperó la línea base y terminó la revisión visual.

## Resumen

| Bloque de trabajo | Pasos hechos | Estado |
|---|---:|---|
| Sub-plan 1 — catálogo, horneador, render | 40 / 40 | **Cerrado** |
| Sub-plan 2 — entidades de bloque | 23 / 23 | **Cerrado** |
| Sub-plan 3 — fluidos y alfa | 9 / 9 | **Cerrado** |
| Sub-plan 4 — GUI y MCP | 8 / 9 | El máximo de 16 ms no se sostuvo en las dos corridas |
| Sub-plan 5 — conversor 3D | 17 / 17 | **Cerrado** |
| **Total** | **97 / 98** | |

## Lo que falta

**Frame con el selector de bloques abierto** (sub-plan 4, tarea 2, paso 2).
Con `DamagedHelmet.glb`, el máximo fue de 13,04 ms en 1.593 frames de la primera
corrida y de 17,89 ms en 4.027 frames al repetir la prueba con el filtro de
fluidos. Con el selector cerrado, la referencia dio 3,90 ms de media y las
muestras tras cerrar el selector dieron 5,02 y 4,55 ms. La comparación de
rendimiento con el selector cerrado queda por confirmar.

Al terminar: marcar esos pasos, retirar la nota "Pendiente de cierre"
de `pendientes-y-mejoras.md` y hacer commit.

## Mediciones de cierre

Detalle y procedimientos en
`docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`, sección
"Cierre de todos-los-bloques".

| Medición | Resultado | Límite |
|---|---:|---:|
| Frame GUI, DamagedHelmet 64 (medición previa) | 2,00 ms | ≤ 3,81 ms |
| Selector abierto, DamagedHelmet 64 | 13,04 / 17,89 ms de máximo | ≤ 16 ms |
| `big_world` | 1,66 s, 81,6 MB | ≤ 1,96 s, ≤ 86 MB |
| Recarga `pueblo` / `ciudad` | 34 / 93 ms | 33 / 95 ms + 5 % |
| Recarga `terreno` | 518–571 ms; sobrecarga propia 77–97 ms frente a 98 ms | 500 ms + 5 % (la variación es del script de Python) |
| `convert` DamagedHelmet 128 | +0,7 a +5,4 % | ≤ +10 % |
| `convert` DamagedHelmet 256 | +6 a +7 % | — |
| `convert --slopes` 128 | +15 % (trabajo nuevo de formas parciales) | — |
| `blocks_showcase_mesh` | **1,20–1,23 ms** en `8f10baa` | línea base 1,39 ms |
| Océano texturizado 256, frame caliente | 1,32 ms (por debajo del frame de DamagedHelmet) | ≤ 1,5× |

## Arreglos de esta sesión

- En `8f10baa` el mallador de `cantera-render` reúne apariencia y clasificación
  de fluidos en una consulta por estado de bloque y salta el aire antes de
  consultar la caché. La bisección situó el salto inicial en `a70f301`.
- En `fbd08ba` el horneador completa las propiedades omitidas de escaleras,
  bloques de césped y carteles colgantes. Una prueba con el cliente 26.2
  compara los modelos obtenidos con los estados escritos completos.
- `67246af` corrigió la orientación de las caras horneadas del visor.
  Con `bdab4f1` el render CPU conserva la opacidad de los objetos sobre un
  fondo transparente, como las miniaturas del selector.
- `e9b1d4a`: los colores por cara salen de `CellColor` a un `FaceMap`
  que solo se llena cuando la paleta los usa. Devolvió el conversor a la
  base. También memoriza la geometría de los candidatos de `--slopes`, que
  había pasado a 5,5 s.
- `5a6cd1f`: el mallador de la GUI consulta fluidos y oclusión por bloque y
  no por celda. La recarga de `pueblo` había subido a 206 ms y la primera
  carga de `terreno` a 146 s.
- `e3dbf97`: el mallador de `cantera-render` formatea cada nombre una sola vez al
  clasificar fluidos.
- `7731228`: se recuperaron de `../cantera-s2` la prueba
  `tinted_leaves_use_default_foliage`, que el plan del sub-plan 5 daba por
  hecha y no estaba en `main`, y el bench `convert_helmet`.

## Limpieza pendiente (no se tocó nada)

- `../cantera-bis` (detached) y `../cantera-base`: worktrees de medición, sin
  trabajo propio. Se pueden quitar con `git worktree remove --force`.
- `../cantera-s1` (`s1-t8`) y `../cantera-s2` (`s2-p5`) tienen cambios sin
  commit. Son versiones anteriores de trabajo que ya está en `main` (Python/MCP
  del sub-plan 4 y conversor del sub-plan 5); lo único que faltaba se recuperó
  en `7731228`.
- `target/bisect`, `target/bisect2`, `target/base` y `target/bench-out`:
  artefactos de medición. `target/bench-out/cantera_7ba6c00_1.exe` es el
  binario base del conversor; conviene guardarlo hasta cerrar el retroceso.
- Se conserva `../cantera-wt` (rama `wip-phase5`). Sus 2 commits (ruido y
  terreno) ya entraron en `main` fusionados en `f283ad8`, así que se puede
  borrar con `git worktree remove ../cantera-wt && git branch -D wip-phase5`.

## Datos útiles

- **Verificación completa:** `cargo fmt --all --check && cargo clippy
  --workspace --all-targets --offline -j 2 -- -D warnings && cargo test
  --workspace --offline -j 2`. Extensión Python:
  `.venv/Scripts/maturin develop --release -m crates/cantera-py/Cargo.toml`
  con `VIRTUAL_ENV=.venv`; luego `pytest crates/cantera-py/tests`.
- **Recarga:** `CANTERA_TEST_PYTHON=.venv/Scripts/python.exe cargo test
  --release -p cantera-gui --test worker -- --include-ignored --nocapture
  measure_reload_latency`.
- **Conversor:** `CANTERA_HELMET_GLB=local/real/DamagedHelmet.glb cargo bench
  -p cantera-core --bench convert_helmet` (opcional `CANTERA_TEST_JAR`).
  `convert` no sobrescribe sin `--force`, y los `.schem` pueden diferir en
  bytes solo por el orden de la paleta: para comparar, decodifica los bloques.
- **Tabla Bedrock:** 70,8 % de cobertura (`69cf387`).

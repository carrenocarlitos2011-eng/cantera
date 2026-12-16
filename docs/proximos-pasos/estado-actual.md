# Estado actual de `cantera` (2026-12-16)

Foto del proyecto al cerrar "todos los bloques" sobre `main`. El código está
completo. Quedan un retroceso de rendimiento en el mallado de `cantera-render`
y dos pasos que necesitan a una persona frente a la GUI.

## Resumen

| Bloque de trabajo | Pasos hechos | Estado |
|---|---:|---|
| Sub-plan 1 — catálogo, horneador, render | 38 / 40 | Faltan la revisión visual y el retroceso de `blocks_showcase` |
| Sub-plan 2 — entidades de bloque | 23 / 23 | **Cerrado** |
| Sub-plan 3 — fluidos y alfa | 9 / 9 | **Cerrado** |
| Sub-plan 4 — GUI y MCP | 8 / 9 | Falta medir el frame con el selector abierto |
| Sub-plan 5 — conversor 3D | 17 / 17 | **Cerrado** |
| **Total** | **95 / 98** | |

## Lo que falta

1. **Retroceso de `blocks_showcase_mesh`** (sub-plan 1, tarea 8, paso 3).
   Mide 1,65 ms frente a 1,39 ms de línea base (+18 %). No tiene límite
   propio, pero es el único retroceso abierto. `48fd695` da 1,42 ms en esta
   máquina, así que la causa está en algún commit posterior que toca
   `crates/cantera-render/src/mesh.rs` o el horneado: fluidos (`9cbcced`,
   `a70f301`, `183e2ab`, `736d9d6`, `875902c`), mallado texturizado
   (`1a49b48`), tintes y UVs (`48dd8b1`) o carteles (`9bfe6b9`). Siguiente
   paso: bisección con
   `cargo bench -p cantera-world --bench blocks_showcase` en un worktree,
   **con `CARGO_TARGET_DIR` absoluto** (relativo, Criterion escribe dentro
   del crate). Candidatos a revisar en `mesh_section`: las búsquedas
   `cache.get(&id.name(), 0)` por cada quad del barrido greedy y
   `texture_tint(&id.name())`, que formatean el nombre del bloque por quad.
   `e3dbf97` ya quitó el formateo repetido al clasificar fluidos (−1,5 %).
2. **Revisión visual** (sub-plan 1, tarea 6, paso 4). Abrir la GUI con
   `local/26.2.jar` y `local/real/DamagedHelmet.glb` y revisar a ojo
   escaleras, vallas, antorchas, plantas, agua, carteles y tintes de bioma.
   Los últimos arreglos (`48dd8b1`, `9bfe6b9`) no se han mirado en pantalla.
3. **Frame con el selector de bloques abierto** (sub-plan 4, tarea 2,
   paso 2). Límite: ≤ 16 ms el peor frame y sin retroceso con el selector
   cerrado. Arrancar la GUI con `CANTERA_FPS=1`, que muestra la media de
   frame, y abrir el selector de reemplazo. No hay modo automático.

Al terminar: marcar esos pasos, retirar la nota "Pendiente de cierre"
de `pendientes-y-mejoras.md` y hacer commit.

## Mediciones de cierre

Detalle y procedimientos en
`docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`, sección
"Cierre de todos-los-bloques".

| Medición | Resultado | Límite |
|---|---:|---:|
| Frame GUI, DamagedHelmet 64 | 2,00 ms | ≤ 3,81 ms |
| `big_world` | 1,66 s, 81,6 MB | ≤ 1,96 s, ≤ 86 MB |
| Recarga `pueblo` / `ciudad` | 34 / 93 ms | 33 / 95 ms + 5 % |
| Recarga `terreno` | 518–571 ms; sobrecarga propia 77–97 ms frente a 98 ms | 500 ms + 5 % (la variación es del script de Python) |
| `convert` DamagedHelmet 128 | +0,7 a +5,4 % | ≤ +10 % |
| `convert` DamagedHelmet 256 | +6 a +7 % | — |
| `convert --slopes` 128 | +15 % (trabajo nuevo de formas parciales) | — |
| `blocks_showcase_mesh` | **1,65 ms (+18 %)** | línea base 1,39 ms |
| Océano texturizado 256, frame caliente | 1,32 ms (por debajo del frame de DamagedHelmet) | ≤ 1,5× |

## Arreglos de esta sesión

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

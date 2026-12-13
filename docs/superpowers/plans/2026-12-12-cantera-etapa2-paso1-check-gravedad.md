# Etapa 2, Paso 1 (`check`: gravedad, andamios y accesibilidad): plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que `w.check()` detecte bloques con gravedad sin soporte (`falling_block`, incluidos los andamios con alcance real ≤ 6) y, con `gameplay=True`, puertas obstruidas y escaleras sin altura libre (`blocked_access`), manteniendo exacta la comprobación incremental (`check_sections`) y expuesto en Python, stubs, MCP y guía del agente.

**Architecture:** todo vive en `cantera-world/src/check.rs` (reglas por bloque sobre `Ctx`, paralelo con `rayon`). El alcance de 6 bloques de los andamios obliga a que una sección dependa de sus **26** vecinas (antes 6): `check_sections` reúne los `BlockId` de ese anillo y un helper público `check_ring` calcula qué secciones re-comprobar tras una edición; la GUI y el fuzzer lo usan. `gameplay` es un campo nuevo de `CheckOptions` que pasa a Python como `gameplay=False`.

**Tech Stack:** Rust (`cantera-world`, `cantera-gui`, `cantera-py`), `rayon`, `glam`, PyO3 + `maturin`, `pytest`.

**Spec:** `docs/proximos-pasos/etapa-2-mejoras-agentes.md` (Paso 1) y `docs/superpowers/plans/2026-12-12-cantera-etapa2-mejoras-agentes.md` (Task 1 original, ahora reemplazada por este plan; las Tasks 2–6 siguen allí).

## Estado actual del árbol (verificado)

- `check.rs` ya tiene `IssueKind::FallingBlock`, `Rule::Falling` (sand, red_sand, gravel, suspicious_*, *_concrete_powder, anvils, dragon_egg) y `Rule::Scaffolding`, pero este último solo mira **un** andamio adyacente: dos andamios flotando se sostienen mutuamente y no hay límite de 6.
- No hay tests de `FallingBlock`/`Scaffolding` en ningún sitio (ni Rust ni Python).
- `check_sections(&self, keys, _opts)` ignora `opts`, solo reúne `BlockId` de la sección y sus 6 vecinas ortogonales; la GUI (`script/mod.rs::recheck`) y el fuzzer `incremental_matches_full` invalidan solo 6 vecinas.
- Sitios que construyen `CheckOptions { .. }` a mano (hay que añadir `gameplay`): `check.rs` tests (4 sitios), `tests/check_incremental.rs:81`, `cantera-gui/src/script/mod.rs:341`, `cantera-py/src/world.rs:839`. `cantera-cli` no lo construye.

## Global Constraints

- Código, docstrings, stubs `.pyi`, `AGENTS.md`, `mcp.py` y mensajes de `Issue` en **inglés**; este documento en español.
- `BlockId` depende del orden de internado: el orden y contenido de los issues no puede depender de su entero (ordenar por `kind` y coordenadas, como ya hace `check`).
- Python da órdenes, Rust trabaja: `World.check` ya libera el GIL con `py.detach`; no añadir bucles Python.
- `crates/cantera-py/tests/test_runtime.py` exige firma y docstring de todo lo público en `__init__.pyi`; tras tocar `cantera-py` recompilar con `maturin develop --release -m crates/cantera-py/Cargo.toml` antes de `pytest`.
- Commits atómicos en `main`, convencionales en inglés, sin `git push` (cada commit termina con la línea `Co-Authored-By` que indique el sistema).

## Decisiones de diseño (cerradas aquí para que el implementador no tenga que inventarlas)

1. **Regla del andamio.** `scaffolding` en `p` es estable si `holds(p - Y)` **o** existe un camino ortogonal horizontal (misma `y`) de bloques `scaffolding` de **≤ 6 pasos** hasta un `q` con `holds(q - Y)`. Si no, `FallingBlock` con el mensaje único `"will fall: no scaffolding with solid support underneath within 6 blocks"` (se descarta la segunda variante del texto original: distinguir "más de 6" de "ninguno" obligaría a explorar toda la componente conexa por un mensaje distinto).
   - Causa raíz: `holds` acepta `scaffolding` y bloques `Falling` debajo, así que una columna sin base solo reporta el bloque inferior.
2. **Dependencia de 26 vecinas.** Un cambio a ≤ 6 bloques horizontales cae en la sección misma o en una de las 26 que la rodean (6 < 16). `check_sections` debe reunir los `BlockId` de las 27 secciones (si no, un `Floor`/`Fluid` en una diagonal se clasificaría como "sólido" por falta de regla).
3. **Qué obstruye (`gameplay`).** `obstructs(p)`: no es aire y su regla no es `Floor | Attached | Hanging | Tall | Fluid | Door` (plantas, antorchas, alfombras, placas, carteles, agua y puertas se pueden atravesar o ya se validan aparte). Todo lo demás (cubos, vallas, cristal, losas…) obstruye.
4. **Puerta obstruida.** Para `*_door[half=lower]` con `facing`: `front = p + dir`, `back = p - dir`; si `obstructs` alguna de las 4 celdas `{front, front+Y, back, back+Y}`, un `BlockedAccess` en la puerta nombrando la primera celda obstruida (orden: front, front+Y, back, back+Y).
5. **Escalera sin altura.** Para `*_stairs` con `half != "top"`: si `obstructs(p+Y)` o `obstructs(p+2Y)`, un `BlockedAccess` en la escalera nombrando la celda (`"has less than 2 blocks of headroom: solid block at (x, y, z)"`).
6. `Rule::Stairs` existe siempre en la tabla de reglas pero solo produce issues con `gameplay == true`; no altera `holds` ni `check_floating`.

## Review Focus

1. Andamios flotando en bucle (2+ adyacentes sin columna): todos reportan; nunca se "sostienen" entre sí (Task 1, test de ciclo).
2. Andamio a distancia exactamente 6 vs 7 de su columna, incluyendo que el brazo cruce una frontera de sección en `x` y en `z` y un salto diagonal de sección (Task 1, test de frontera + fuzzer con anillo de 26).
3. Pila de arena de 3 sobre aire reporta **solo la base**; sobre `water`, `lava` o antorcha también cae (Task 1).
4. `check_sections` incremental sigue siendo idéntico a `check` completo tras editar el soporte en la frontera de sección (`y=15`/`y=16`) y en esquinas diagonales (Task 1).
5. `gameplay=False` (por defecto) no cambia ningún resultado existente: los ejemplos `casa`, `torre`, `castillo`, `pueblo`, `ciudad` siguen limpios (Tasks 2 y 3).

---

## Task 1: `falling_block` completo — andamios ≤ 6 y vecindad de 26 secciones

**Files:**
- Modify: `crates/cantera-world/src/check.rs` (regla `Scaffolding`, `check_sections`, nuevo `check_ring`, tests unitarios)
- Modify: `crates/cantera-world/src/lib.rs` (re-exportar `check_ring`)
- Modify: `crates/cantera-world/tests/check_incremental.rs`
- Modify: `crates/cantera-gui/src/script/mod.rs` (`recheck`)

**Interfaces:**
- Produces: `pub fn check_ring(keys: impl IntoIterator<Item = IVec3>) -> Vec<IVec3>` en `check.rs`, re-exportada como `cantera_world::check_ring`: cada clave más sus 26 vecinas, ordenadas por `to_array()` y sin duplicados.
- Produces: `IssueKind::FallingBlock` con los dos mensajes de la regla (`"will fall: nothing solid under it"` para `Falling`, el mensaje único de la decisión 1 para `Scaffolding`).

- [ ] **Step 1: Escribir los tests unitarios que fallan** en el `mod tests` de `check.rs` (usan `floor()`, `kinds()` y `block()` ya existentes; suelo de piedra `y=0`, `x,z∈0..=9`):
  - `gravity_blocks_over_air_report_falling_block`: para cada `sand, red_sand, gravel, white_concrete_powder, anvil, chipped_anvil, damaged_anvil, dragon_egg` colocado en `(2,3,2)` → `kinds(&w) == [(IssueKind::FallingBlock, Some(IVec3::new(2,3,2)))]`; el mismo bloque en `(2,1,2)` (sobre `stone`) → `[]`.
  - `gravity_block_over_fluid_torch_falls_and_stack_reports_only_its_base`: `sand` sobre `water` dentro de un cuenco de `stone` (ya cubierto por `loose_fluid` si no está contenida: usar cuenco cerrado) y sobre `torch` → `FallingBlock`; columna `sand` en `y=3,4,5` sobre aire → un único issue en `y=3`; columna `y=1,2,3` sobre `stone` → `[]`.
  - `scaffolding_holds_up_to_six_blocks_from_a_supported_column`: columna `scaffolding` `(0..=0, y=1..=5, z=0)` más brazo en `y=5` con `x=1..=6` → sin issues; añadir `x=7` → exactamente `[(FallingBlock, Some((7,5,0)))]`.
  - `floating_scaffolding_loops_do_not_hold_each_other`: dos `scaffolding` adyacentes en `(3,8,3)` y `(4,8,3)` → ambos `FallingBlock`; un anillo 2×2 en `y=8` → los 4.
  - `scaffolding_arm_crosses_section_borders`: suelo `stone` extendido a `x=0..=40` en `z=0`, columna en `x=14`, brazo en `y=5` de `x=15..=20` (cruza `x=15|16`) → limpio; con `x=21` → solo `(21,5,0)`. Repetir la forma en `z` con coordenadas negativas (`z=-1..-7`) y con un brazo diagonal en escalera (no ortogonal) que **sí** debe fallar.
  - Mensaje: el de `Scaffolding` contiene `"within 6 blocks"`.
- [ ] **Step 2: Escribir el test de `check_ring`**: `check_ring([IVec3::ZERO]).len() == 27`, contiene `(1,1,1)` y `(-1,-1,-1)`; `check_ring([ZERO, X])` tiene 36 claves sin duplicados y está ordenado.
- [ ] **Step 3: Run** `cargo test -p cantera-world check::` → FAIL (compila solo tras el stub de `check_ring`; los de andamio fallan por lógica).
- [ ] **Step 4: Implementar** en `check.rs`:
  - `Ctx::scaffold_supported(&self, p: IVec3) -> bool`: BFS ortogonal horizontal con profundidad máxima 6 sobre celdas cuyo `base_id` sea `minecraft:scaffolding`; devuelve `true` al encontrar `q` con `holds(q - IVec3::Y)`. Sustituye al cuerpo actual de `Rule::Scaffolding if !self.holds(below)`. Sin asignaciones salvo un `Vec`/`FxHashSet` pequeño local (solo corre cuando `holds(below)` falla).
  - `pub fn check_ring(...)` como en Interfaces.
  - `World::check_sections`: reunir `BlockId` sobre `check_ring(keys)` (27 secciones por clave, mismo `match` que hoy) y actualizar el comentario de doc ("the 6 next to it" → "the 26 around it"; "re-checking the touched sections and `check_ring` of them").
- [ ] **Step 5: Run** `cargo test -p cantera-world check::` → PASS.
- [ ] **Step 6: Ampliar el fuzzer** en `tests/check_incremental.rs`:
  - Añadir a `BLOCKS`: `"sand"`, `"gravel"`, `"anvil"`, `"scaffolding"`, `"scaffolding"` (repetido para que haya racimos).
  - En `random_world`, plantar un brazo determinista de andamios que cruce la frontera `x=15|16` (columna sobre el suelo + 6 bloques en `y=5`), para que el BFS entre secciones se ejercite siempre.
  - En `incremental_matches_full`, sustituir el cálculo manual de las 6 vecinas por `cantera_world::check_ring(touched)`; así el test **falla si el anillo fuera de 6** (comprobarlo una vez cambiando temporalmente `check_ring` a 6 vecinas: debe fallar, y revertir).
  - Test nuevo `scaffolding_support_removed_across_a_diagonal_section`: mundo con columna en la sección `(0,0,0)` y brazo que termina en la `(1,0,1)` (columna en `x=14,z=14`, brazo en `y=5` hacia `+x` hasta `x=16`… y un tramo en `+z`); actualizar `cache` con `check_ring` tras quitar el `stone` bajo la columna y comprobar igualdad con `all_sections`.
  - Test nuevo `sand_support_toggled_on_a_section_border`: `sand` en `y=16`, `stone` en `y=15` (frontera `y`); quitar y devolver el `stone` → `incremental` == completo en cada paso.
- [ ] **Step 7: Run** `cargo test -p cantera-world` → PASS (los tests de `check_incremental` incluidos).
- [ ] **Step 8: GUI** — en `cantera-gui/src/script/mod.rs::recheck`, construir `key_vec` con `cantera_world::check_ring(keys.iter().copied())` en lugar de `keys.iter().copied().collect()`. `with_neighbors` (remallado) **no se toca**. Añadir un test en el módulo de tests de `script/mod.rs` que, tras `recheck` con la clave de un andamio editado, deje en `sess.issues` el issue de un andamio de una sección diagonal (reutilizar el patrón del test de la línea ~630).
- [ ] **Step 9: Run** `cargo test --workspace` → PASS.
- [ ] **Step 10: Commit** `feat(check): scaffolding support within 6 blocks and 26-section incremental ring`.

---

## Task 2: `gameplay` — `blocked_access` en puertas y escaleras

**Files:**
- Modify: `crates/cantera-world/src/check.rs` (`IssueKind::BlockedAccess`, `CheckOptions.gameplay`, `Rule::Stairs`, `Ctx.gameplay`, tests)
- Modify: `crates/cantera-world/tests/check_incremental.rs` (campo nuevo en `opts()`, caso en el fuzzer)
- Modify: `crates/cantera-gui/src/script/mod.rs:341` (`gameplay: false`)

**Interfaces:**
- Consumes: `check_ring` (Task 1).
- Produces: `CheckOptions { floating, ground, gameplay: bool, limit, data_version }` (el campo `gameplay` va tras `ground`); `IssueKind::BlockedAccess` con `name() == "blocked_access"` y orden de enum entre `FallingBlock` y `Floating`.
- `check_sections` pasa a leer `opts.gameplay` (el parámetro deja de llamarse `_opts`); `check()` también.

- [ ] **Step 1: Escribir los tests que fallan** en `check.rs` (primero se añade `gameplay: false` a los 4 literales existentes y `gameplay` a `opts()` para que compile; los tests nuevos usan `CheckOptions { gameplay: true, ..opts() }`):
  - `doors_are_blocked_only_with_gameplay`: puerta `oak_door[half=lower,facing=south]` en `(4,1,4)` (+ mitad superior) en un muro; `stone` en `(4,1,5)` (delante) → `gameplay=false`: `[]`; `gameplay=true`: `[(BlockedAccess, Some((4,1,4)))]` y el mensaje contiene `"(4, 1, 5)"`. Otro caso: `stone` en `(4,2,3)` (detrás, a la altura de la cabeza, `back+Y`) → bloqueada. Una `torch`/`poppy`/`white_carpet` delante → no bloquea. Puerta libre → `[]`.
  - `stairs_need_two_blocks_of_headroom_with_gameplay`: `oak_stairs[facing=north,half=bottom]` en `(2,1,2)`; `stone` en `(2,3,2)` → `gameplay=false` `[]`, `gameplay=true` `[(BlockedAccess, Some((2,1,2)))]`; `stone` en `(2,4,2)` → `[]` en ambos; `half=top` con techo bajo → `[]` (no aplica).
  - `blocked_access_has_its_name`: `IssueKind::BlockedAccess.name() == "blocked_access"`.
- [ ] **Step 2: Run** `cargo test -p cantera-world check::` → FAIL.
- [ ] **Step 3: Implementar** según las decisiones 3–6: `Rule::Stairs { }` en `rule_of` (`base.ends_with("_stairs")` con `half != "top"`), `Ctx.gameplay` rellenado desde `opts` en `check` y `check_sections`, `Ctx::obstructs(&self, p: IVec3) -> bool`, y los dos brazos de `Ctx::check` (la puerta inferior: tras sus comprobaciones actuales, solo si `self.gameplay`; la escalera: solo si `self.gameplay`). `rules(ids)` no cambia.
- [ ] **Step 4: Fuzzer** — en `check_incremental.rs` añadir `gameplay` a `opts()` (valor `true`, así el incremental ejercita también la regla) y a `BLOCKS` `"oak_stairs[facing=north,half=bottom]"`; mantener la comparación completa `check_sections` vs `check`. Actualizar el rango de coordenadas si hace falta para que las puertas del mundo aleatorio tengan vecinos sólidos.
- [ ] **Step 5: GUI** — `check_options()` devuelve `gameplay: false`.
- [ ] **Step 6: Run** `cargo test --workspace` → PASS.
- [ ] **Step 7: Commit** `feat(check): optional gameplay checks for blocked doors and low stair headroom`.

---

## Task 3: Exponer `gameplay` y `falling_block`/`blocked_access` en Python, stubs, MCP y guía

**Files:**
- Modify: `crates/cantera-py/src/world.rs` (firma de `World.check`)
- Modify: `crates/cantera-py/src/check.rs:31` (docstring de `Issue.kind`)
- Modify: `crates/cantera-py/python/cantera/__init__.pyi` (firma/docstring de `check`, `Issue.kind`)
- Modify: `crates/cantera-py/python/cantera/mcp.py` (schema y llamada de `check`)
- Modify: `crates/cantera-py/python/cantera/AGENTS.md` (lista de tipos de `check`)
- Modify: `crates/cantera-py/README.md:92` (tabla de tipos)
- Modify: `crates/cantera-py/tests/test_check.py`, `crates/cantera-py/tests/test_mcp.py`

**Interfaces:**
- Consumes: `CheckOptions.gameplay` (Task 2).
- Produces: `World.check(self, region=None, *, floating=True, ground=None, gameplay=False, limit=50) -> CheckReport`; `Issue.kind` puede ser `"falling_block"` o `"blocked_access"`.

- [ ] **Step 1: Escribir los tests que fallan** en `test_check.py` (usando `floor()` y `kinds()`):
  - `test_falling_blocks_are_reported_with_coordinates` (parametrizado con `sand`, `gravel`, `white_concrete_powder`, `anvil`): bloque en `(3,5,3)` sobre aire → `kinds(w.check(floating=False)) == ["falling_block"]`, `issue.pos == (3,5,3)`; sobre `stone` limpio.
  - `test_scaffolding_range`: columna + brazo de 6 limpio; 7 → un `falling_block` en el séptimo; dos andamios flotando → dos issues.
  - `test_gameplay_flag_is_opt_in`: puerta con `stone` delante: `w.check(floating=False).ok` y `kinds(w.check(floating=False, gameplay=True)) == ["blocked_access"]`; escalera con techo bajo igual.
  - `test_check_signature_is_keyword_only_for_gameplay`: `w.check(None, True)` lanza `TypeError`.
  - En `test_mcp.py`: `client.tool("check", floating=False, gameplay=True)` sobre el mismo mundo devuelve texto con `blocked_access`.
- [ ] **Step 2: Run** `pytest crates/cantera-py/tests/test_check.py crates/cantera-py/tests/test_mcp.py` → FAIL (`gameplay` desconocido).
- [ ] **Step 3: Implementar** el binding: `#[pyo3(signature = (region=None, *, floating=true, ground=None, gameplay=false, limit=50))]`, campo `gameplay` en `CheckOptions`, docstring ampliada (gravedad, andamios ≤ 6, `gameplay`). Actualizar los textos de `Issue.kind` en `check.rs` y `__init__.pyi` para listar los 8 tipos; `mcp.py`: `gameplay` boolean en el schema (descripción "also report doors with a solid block in front/behind and stairs with less than 2 blocks of headroom (default false)") y `gameplay=bool(args.get("gameplay", False))`; `AGENTS.md` y `README.md`: filas/viñetas de `falling_block` (qué bloques; andamios a más de 6) y `blocked_access` (solo con `gameplay=True`).
- [ ] **Step 4: Build & run** `maturin develop --release -m crates/cantera-py/Cargo.toml` y `pytest crates/cantera-py/tests` → PASS (incluido `test_stub_covers_every_public_name_with_a_docstring`).
- [ ] **Step 5: Ejemplos limpios** — `pytest crates/cantera-py/tests/test_examples.py` → PASS (`casa`, `torre`, `castillo`, `pueblo`, `ciudad` sin falsos positivos con el `check()` por defecto). Además, una pasada informativa: `python -c "import sys; sys.path.insert(0,'crates/cantera-py/examples'); import casa,torre,castillo,pueblo,ciudad; [print(m.__name__, m.build().check(gameplay=True, floating=False)) for m in (casa,torre,castillo,pueblo,ciudad)]"`. Si `blocked_access` marca algo legítimo del ejemplo (p. ej. escaleras bajo un techo real), anotarlo en el mensaje del commit; si marca algo que es un falso positivo de la regla, ajustar `obstructs`/la regla y su test, no el ejemplo.
- [ ] **Step 6: Commit** `feat(py): check(gameplay=) and falling_block/blocked_access in stubs, MCP and guides`.

---

## Verificación final del Paso 1

- [ ] `cargo test --workspace` y `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --check` (el CI ya falló antes por fmt/clippy: ver commit `31fbfdf`).
- [ ] `pytest crates/cantera-py/tests` tras `maturin develop --release`.
- [ ] `git log --oneline -4` muestra los tres commits; `git status` limpio.
- [ ] Marcar el Paso 1 como hecho en `docs/proximos-pasos/pendientes-y-mejoras.md` y quitar el aviso "Paso 1" de la tabla de brechas en el plan general.
- [ ] Registrar en `docs/superpowers/specs/2026-12-11-cantera-world-arquitectura-y-decisiones.md` una entrada `W33b` (para no pisar `W34`–`W37`, reservadas a los pasos 2–4): "`check_sections` depende de las 26 secciones vecinas; helper `check_ring`".

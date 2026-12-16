# Pendientes y próximas mejoras de `cantera`
> **Fecha de corte:** 2026-12-12 (referencia: rama `main`, commit `3b409b9`).
>
> Este documento reúne:
> 1. **Lo que falta por terminar** según la hoja de ruta actual, planes activos y limitaciones conocidas.
> 2. **Nuevas ideas y mejoras propuestas** alineadas con los objetivos y principios del proyecto (*"Python da órdenes, Rust hace el trabajo"*, memoria dispersa `O(construido)`, operaciones paralelas sin GIL, determinismo y bucle visual/validado para agentes y constructores).

---

## 1. Lo que le falta hoy al proyecto

### A. ~~Terminar la Fase 7 en curso (`cantera-gui` + `EditedWorld` + scripts en vivo)~~ ✅ Completada
Referencia: `docs/superpowers/plans/2026-12-11-cantera-fase7-gui.md` (Tareas 1 a 16 completadas).

- [x] ~~**Tarea 9 — Migrar `Project` y herramientas de la GUI a `EditedWorld`**~~
- [x] ~~**Tarea 10 — *Greedy meshing* en la GUI**~~
- [x] ~~**Tarea 11 — *Frustum culling* y reutilización de buffers GPU**~~
- [x] ~~**Tarea 12 — LOD lejano**~~
- [x] ~~**Tarea 13 — Protocolo binario y pool de workers en Rust**~~
- [x] ~~**Tarea 14 — Vigilancia de archivos con `notify` + respaldo `mtime`**~~
- [x] ~~**Tarea 15 — Sesión de script, capa `.edits.json` y panel inferior**~~
- [x] ~~**Tarea 16 — Ejemplo `terreno.py`, mediciones y cierre documental**~~

### B. ~~Fase 8 de la hoja de ruta: Exportación directa a mundos Anvil (`.mca`)~~ ✅ Completada
Referencia: `docs/superpowers/specs/2026-12-11-cantera-python-roadmap.md` (Fase 8).

- [x] ~~**Integrar escritura de regiones `.mca` (Minecraft Java 1.18+) en `cantera-world`**~~: implementado en `crates/cantera-world/src/anvil.rs` con escritura paralela, `isLightOn = 0`, heightmaps `MOTION_BLOCKING` / `WORLD_SURFACE`, preservación de chunks existentes, soporte de `y_offset` arbitrario y copia de seguridad automática (`region.backup-<timestamp>`).
- [x] ~~**Generación de `level.dat` para carpetas nuevas**~~: genera `level.dat` jugable (Creative, mundo plano vacío, spawn sobre la construcción) cuando la carpeta destino aún no es un mundo.
- [x] ~~**Exponer exportación a mundo en Python, CLI y GUI**~~: `World.save_world(...)` y `World.save_parts(...)` en Python (`cantera-py`), `--world` / `--split` en `cantera convert` y `cantera run`, y opciones **Export to Minecraft world…** / **Export split .litematic…** en `cantera-gui`.
- [x] ~~**Exportación particionada a múltiples `.litematic`**~~: `World::save_parts(...)` divide construcciones grandes en mosaicos de tamaño configurable omitiendo los vacíos.

### C. Deuda técnica, validación pendiente y limitaciones actuales

- [x] **Ejecutar CI y flujo de publicación en GitHub Actions** (hecho, ver `validacion-ci.md`): probar en GitHub `ci.yml`, `release.yml`, `wheels.yml`, compilación en macOS y el instalador de Windows (`installer/cantera.iss`).
- [x] **Verificación visual dentro de Minecraft** (hecho 2026-12-13, ver `verificacion-minecraft.md`): abrir los `.litematic` generados por `examples/` (`casa`, `torre`, `castillo`, `pueblo`, `ciudad`) dentro del juego con Litematica y WorldEdit para confirmar visualmente escaleras, puertas rotadas y carga sin avisos.
- [x] ~~**Completar versiones intermedias en tablas de datos**~~ (hecho 2026-12-13: tablas regeneradas con `.jar` de 1.20, 1.21 a 1.21.11 y 26.2; `1.21.9` y `1.21.10` añadidas a `version.rs`; decisión `D25` resuelta)
- [x] ~~**Limitaciones del renderer sin ventana (`cantera-render`)**~~: geometría no cúbica compartida en `cantera-core::shape` (escaleras, losas, puertas, trampillas, vallas, muros, paneles, antorchas y plantas) integrada en `cantera-render/src/mesh.rs` a LOD 0.
- [x] ~~**Reglas faltantes en `World.check()`**~~: añadida regla `falling_block` (`IssueKind::FallingBlock`) en `cantera-world/src/check.rs` para `sand`, `red_sand`, `gravel`, `suspicious_*`, `*_concrete_powder`, `anvil`, `dragon_egg` y `scaffolding` (apoyo real a ≤ 6 bloques; sin ciclos en el aire). Etapa 2 Paso 1 completo: `w.check(gameplay=True)` añade `blocked_access` (puertas obstruidas, escaleras sin 2 bloques de altura) y `check_ring` mantiene exacta la comprobación incremental.
- [x] ~~**Limitaciones del conversor 3D (`cantera-core`)**~~: añadido *dithering* espacial 3D en OKLab (`--dither` en `cantera convert`, `Matcher::nearest_dithered`) y preservación de *block entities* NBT al importar/exportar schematics (`Imported.block_entities_data`, `write_*_with_entities`); voxelización con escaleras/losas y cristal: `--slopes` y `--alpha glass` (sección 2.D).
- [x] ~~**GUI — Internacionalización (i18n)**~~ (base EN/ES en `crates/cantera-gui/src/i18n.rs` + selector de idioma en `Settings`; Web/WASM descartado para modo nativo con scripts/procesos).
- [x] **Sub-plan 1 — catálogo + horneador + render** (Tareas 1–8 de `docs/superpowers/plans/2026-12-15-todos-los-bloques-1-catalogo-horneador.md`; cobertura con cliente 26.2 y horneado en 1.54 s. Referencia de bloques builtin: `docs/proximos-pasos/builtin-blocks.txt`. Frame GUI 2,00 ms y recarga dentro de límites; solo falta la revisión visual con `.jar` (Tarea 6, Paso 4). Ver `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`).
- [x] **Sub-plan 2 — entidades de bloque** (`docs/superpowers/plans/2026-12-16-todos-los-bloques-2-entidades.md`): modelos y texturas dinámicas para cofres, camas, shulkers, campanas, conduit, libros, carteles, estandartes, cabezas y vasijas decoradas; integración en GUI y render, cobertura con `.jar` real.
- [x] **Sub-plan 3 — fluidos, alfa y mediciones** (clasificación real con cliente 26.2 y bench GPU offscreen ocean_frame; océano texturizado a 256 con frame caliente de 1,32 ms, por debajo del frame de DamagedHelmet (2,00 ms); `big_world` 1,66 s / 81,6 MB. Resultados en `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`).
- [x] **Sub-plan 4 — GUI y MCP** (`docs/superpowers/plans/2026-12-16-todos-los-bloques-4-gui-mcp.md`): búsqueda por familias y sugerencias, selector con miniaturas/propiedades, herramienta `blocks` y catálogo del cliente. Pendiente medir a mano el frame con el selector abierto (`CANTERA_FPS=1`).
- [x] **Sub-plan 5 — conversor 3D** (`docs/superpowers/plans/2026-12-16-todos-los-bloques-5-conversor.md`): colores por cara y opacidad medida, orientación según caras expuestas, formas parciales extendidas y selección de bloques translúcidos.
- **Pendiente de cierre:** retroceso de `blocks_showcase_mesh` (1,65 ms frente a 1,39 ms; ver `estado-actual.md`). Requieren a una persona frente a la GUI: revisión visual con `local/26.2.jar` y DamagedHelmet (escaleras, vallas, antorchas, plantas, agua, carteles, tintes) y frame con el selector de bloques abierto (≤ 16 ms). El resto de las mediciones está dentro de límites; ver `docs/proximos-pasos/estado-actual.md`.
- **Rendimiento texturizado** (commit `1a49b48`): piedra a tamaño 128 bajó de 28,3 s a 0,5 s; tamaño 256 se completó sin OOM.

---

## 2. Qué se le podría agregar acorde a sus objetivos

### A. Para potenciar el bucle autónomo de agentes (Construir → Ver → Validar → Corregir)

- [x] ~~**Auto-conexión de estados de bloque en Rust (`w.connect()`)**~~ (hecho: `connect.rs`, decisión W36)
  Pasada paralela por secciones en `cantera-world` que ajuste automáticamente propiedades dependientes de vecinos: esquinas de escaleras (`shape=inner_left`, `outer_right`, etc.) y conexiones `north/east/south/west` en vallas (`fence`), muros (`wall`), paneles de cristal (`glass_pane`) y barrotes (`iron_bars`). Evita cálculos complejos o bucles en Python.
- [x] ~~**Geometría no cúbica completa, transparencia y marcadores de errores en `cantera-render` y `cantera-gui`**~~ (hecho: geometría real de cliente con quads libres/modelos horneados, formas de bloque y entidades; pasada translúcida ordenada en GUI y render; `highlight_issues`; referencias: sub-planes 1 y 3 de `docs/superpowers/plans/`. La comprobación visual final con `.jar` queda pendiente por defectos de tinte, agua y cartel.)
  - Ampliar `cantera-core::shape` para dibujar **brazos conectados** (`north/east/south/west`) en vallas, muros, paneles de cristal y barrotes, **esquinas de escaleras** (`shape=inner_* / outer_*`) y **cajas de colisión propias** para bloques no cúbicos comunes (camas, cofres, barriles/faroles, yunques, botones, placas de presión, escaleras de mano, cadenas, campanas, etc.).
  - Mejorar el soporte de **bloques transparentes y translúcidos** (cristal, cristal tintado, hielo, agua, hojas, miel, slime) y huecos/aberturas sin oclusión falsa entre caras adyacentes.
  - Opción `w.render("debug.png", highlight_issues=True)` que superponga marcadores visuales sobre las coordenadas reportadas por `w.check()`.
- [x] ~~**Nuevas validaciones físicas y arquitectónicas en `w.check()`**~~ (hecho: `falling_block`, `blocked_access` y `spawnable` con luz de bloque 0 en interiores techados)
  - **`falling_block`**: arena, grava, polvo de hormigón, yunques o andamios con aire debajo.
  - **Accesibilidad / escala de jugador (opcional)**: puertas obstruidas, escaleras sin 2 bloques libres de altura para pasar, o interiores cerrados con nivel de luz 0 (`spawnable` para construcciones survival).
- [x] ~~**Planos de corte en texto (`w.slice_text(y=..., region=...)`)**~~ (hecho: decisión W35)
  Generar una planta o alzado 2D en ASCII con leyenda automática de símbolos, ideal para que un LLM verifique alineación exacta de muros, puertas y pasillos con muy pocos tokens.

### B. Nuevas primitivas geométricas y procedurales en Rust

- [x] ~~**Primitivas arquitectónicas compuestas (`roof`, `arch`, `dome`, `torus`, `spline`)**~~ (hecho 2026-12-13: `w.roof`, `w.arch`, `w.dome`, `w.torus` y `w.sweep` a lo largo de una curva Catmull-Rom)
  Generadores nativos en Rust para tejados a dos/cuatro aguas o cónicos (colocando automáticamente `stairs` y `slabs` bien orientadas), arcos, cúpulas y barridos a lo largo de curvas Bézier / Catmull-Rom (puentes curvos, murallas orgánicas, cuevas, raíces).
- [x] ~~**Caminos inteligentes con *pathfinding* A\* sobre el terreno**~~ (hecho 2026-12-13: `w.road(..., max_slope=, slab=, max_cut=, bridge=)` en `pathfind.rs`)
  Ampliar `w.road(...)` en `terrain.rs` para buscar trazados que respeten una pendiente máxima sobre el `heightmap`, coloquen losas/escaleras en subidas suaves, excaven pequeños desmontes o tiendan puentes simples al cruzar agua.
- [x] ~~**Intemperie y máscaras ambientales paralelas (`w.weather()` / pintado por exposición)**~~ (hecho 2026-12-13: `weather.rs`, nieve, musgo cerca del agua y desgaste con semilla)
  Operaciones masivas en Rust basadas en vecindad y exposición: acumular nieve en caras superiores vistas desde el cielo por encima de cierta cota, musgo/bloques agrietados cerca del agua o desgaste determinista en aristas.

### C. Puente bidireccional Humano ↔ Agente (GUI + MCP)

- [x] **Sincronización en vivo entre `cantera.mcp` y `cantera-gui`** (hecho: servidor local con token en la GUI, `_live.py`, herramientas `live_status` y `user_edits`)
  Permitir que una sesión del servidor MCP (`python -m cantera.mcp`) se conecte a una ventana abierta de `cantera-gui`: los cambios del agente se ven al instante en 3D, y los retoques manuales del usuario quedan disponibles para que el agente los consulte o respete.
- [x] **Guardar selección de la GUI como `Template` reutilizable** (hecho: botón «Guardar como plantilla…» en la fila de selección, ancla esquina mínima o centro de la base)
  En la herramienta `Select` de `cantera-gui`, añadir exportación directa de la caja seleccionada a `.litematic` / `.schem` (o plantilla con ancla elegible) para reutilizar piezas retocadas a mano desde scripts con `c.load(...)` y `paste_many`.

### D. Evolución "v2" del conversor 3D y formatos de salida

- [x] ~~**Voxelización con escaleras, losas, transparencias y huecos en `cantera convert`**~~ (hecho: `--slopes`; `--alpha glass` elige bloques translúcidos por color y opacidad medida cuando hay `.jar`, y conserva la lista fija de cristales sin él)
  Aprovechar el muestreo denso por subceldas (`2×2×2`) y normales de superficie previsto en el diseño `v1` (`D5`/`D9`) para colocar losas y escaleras orientadas en pendientes y bordes del modelo 3D; soportar **materiales/texturas con canal alfa** para emitir bloques transparentes/translúcidos (cristales, paneles, hojas, hielo) o **huecos reales** (*alpha cutout* / aberturas en el modelo) sin rellenarlos como cubos opacos.
- [x] ~~***Dithering* espacial 3D opcional en OKLab (`--dither`)**~~ (hecho: `Options.dither` en `cantera-core/src/grid.rs` y `Matcher::nearest_dithered`)
  Suavizar degradados de color en estatuas, terrenos y texturas grandes evitando bandas planas cuando la paleta es reducida.
- [x] **Soporte básico de *Block Entities* comunes** (hecho: `w.sign/chest/barrel/banner`, guardadas en `World`, copiadas/pegadas con `Template`, escritas en `.schem`, `.litematic` y carpetas de mundo; la GUI avisa solo de entidades que no puede leer)
  La *preservación* al importar/exportar schematics ya está hecha (sección 1.C). Pendiente: *crear* carteles con texto (`w.sign(pos, lines)`), contenedores (`chest`, `barrel`) y estandartes desde Python, guardarlos en `World` y conservarlos al editar en la GUI.
- [x] **Más formatos y utilidades de Survival** (hecho: `w.materials("md"|"csv"|"text")` y `--materials lista.csv|.md|.txt` con stacks y Shulker Boxes de 27 stacks; `w.save("x.mcstructure")` para Bedrock; `w.save_nbt_parts(carpeta)` con estructuras `.nbt` vanilla de hasta `48³`; opciones en el menú Export de la GUI; tabla Bedrock ampliada para familias comunes de construcción; cobertura medida 70,8 % (841/1.188 ids de bloque elegibles del registro 26.2); los bloques no mapeados siguen saliendo como aire con aviso)



# Rediseño dinámico, estético y funcional de `cantera-gui` — Plan de implementación

> **Para quien ejecute:** cada tarea es atómica, compila en limpio y deja `main` en verde. Seguir flujo TDD: escribir primero las pruebas unitarias/de integración de la tarea, comprobar que fallan, implementar el cambio mínimo limpio y verificar formato, lints, pruebas y presupuesto de rendimiento antes de hacer commit. Los pasos usan casillas (`- [ ]`).

**Objetivo:** implementar de extremo a extremo las **58 propuestas** de `docs/propuesta-mejoras-ui.md` para transformar `cantera-gui` en una aplicación 100 % coherente en idioma y nombres, adaptable en escala y distribución, visualmente rica (superficies con profundidad, temas, miniaturas 3D reales, shaders con AO, emisión/Bloom y Fresnel) y altamente interactiva en 3D (cámara amortiguada + vuelo `WASD`, gizmo cardinal, pincel volumétrico, trazo continuo, fantasmas 3D, nodos arrastrables, corte `Y` en vivo, Rayos X, `Ctrl+K` y *Pie Menu*).

**Arquitectura:**
- **Separación estricta dominio vs. UI:** la geometría de cámara, interpolación, gizmo, raycasting, pinceles volumétricos, bote de pintura 3D, búsqueda difusa de `Ctrl+K`, nombres traducidos de bloques, agrupación de materiales y cálculos de mapa topográfico viven en módulos puros sin `egui`/`wgpu`, probados con `cargo test` rápido.
- **Modularización previa de `app.rs`:** `crates/cantera-gui/src/app.rs` tiene hoy `5 380` líneas. La **Fase 0** extrae el dibujo en submódulos cohesivos bajo `crates/cantera-gui/src/ui/` antes de añadir nuevas vistas, evitando un monolito inmanejable y permitiendo paralelizar tareas en *worktrees*.
- ** Visor `wgpu` sin regresiones de mallado:** los efectos en tiempo real (plano de corte `Y`, Rayos X por material, atmósfera/luz, cortina Antes/Después, destello de secciones modificadas por IA) se resuelven mediante uniformes de shader y *scissor/depth passes* sin remallar el mundo. La oclusión ambiental (AO) por vértice se calcula en `mesher.rs` sobre un búfer plano `18³` en pila para conservar la latencia base.

**Stack:** Rust 2021, `eframe`/`egui` 0.38 (`wgpu`), `egui-phosphor` 0.15, `glam` 0.29, `rayon` 1, Inter 4.x (OFL), crates internos `cantera-core`, `cantera-world` y `cantera-render`.

**Specs de referencia:**
- Propuesta funcional y visual: `docs/propuesta-mejoras-ui.md` (`#1`–`#58`)
- Guía de identidad visual vigente: `docs/diseno-ui.md`
- Línea base de rendimiento: `docs/proximos-pasos/estado-actual.md` y `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`

---

## Restricciones globales

1. **Presupuesto de rendimiento innegociable (`estado-actual.md`):**
   - Tiempo de frame en visor caliente (*DamagedHelmet* tamaño 64): **≤ 3,81 ms** (base actual ~2,00 ms; con Bloom desactivado o activo en calidad estándar no debe superar el umbral).
   - Catálogo / selector de bloques abierto: **≤ 16 ms** de pico; máximo **1 subida de textura por frame** en `Thumbs::begin_frame` y cancelación inmediata por generación al cambiar búsqueda/familia o cerrar.
   - Mallado `blocks_showcase_mesh`: **≤ 1,39 ms** (actual 1,20–1,23 ms).
   - Latencia de recarga de scripts (`pueblo` 33 ms, `ciudad` 95 ms, `terreno` 500 ms): **≤ +5 %**.
2. **Cero consumo en reposo (*Zero-Idle Repaint*):**
   - Las animaciones (`#17` cámara suave, `#32` destello IA, `#34` *turntable*, `#49` micro-animaciones, `#50` temporizador de *toasts*) **solo** piden `ctx.request_repaint()` (o `request_repaint_after`) mientras quede delta activo mayor a `ε`. Con la escena quieta, la app emite **0 repintados por segundo**.
3. **Compatibilidad hacia atrás de `Settings` y `.cantera`:**
   - Todo campo nuevo en `Settings` lleva `#[serde(default)]` con valores por defecto idénticos o equivalentes al comportamiento sano actual, verificado con pruebas de deserialización desde JSON antiguo.
4. **Contraste WCAG y disciplina cromática (`docs/diseno-ui.md`):**
   - `theme::tests::palettes_meet_contrast` debe validar las **5 paletas × 5 colores de acento**: `text/bg_sunken ≥ 4.5`, `text/panel_base ≥ 4.5`, `text/card_elevated ≥ 4.5`, `accent_text/accent ≥ 4.5` y `text_weak/panel_base ≥ 3.0`.
   - Mantener la regla de **un único botón CTA primario relleno de acento** por vista principal (`ui_kit::primary_button`), reservando `accent_soft` para selecciones y estados activos.
   - Prohibido escribir `Color32::from_rgb(...)` sueltos en paneles: todo color sale de `Palette`.
5. **Cero activos propietarios de Mojang en el repositorio:**
   - Las pruebas de idiomas del `.jar` (`es_es.json`, `en_us.json`), bloques emisivos y texturas usan archivos ZIP sintéticos (`fake_jar`). Las pruebas contra cliente real van con `#[ignore]` leyendo `CANTERA_TEST_JAR`.
6. **Puerta de calidad en cada tarea:**
   - `cargo fmt --all --check`
   - `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings`
   - `cargo test --workspace --offline -j 2`

---

## Puntos a vigilar (riesgos técnicos y casos borde)

1. **Colisión entre clic izquierdo para pintar en arrastre (`#21`) y orbitar la cámara:**
   - En herramientas `Place`, `Paint` y `Remove`, el clic izquierdo coloca/pinta en trazo continuo; orbitar pasa siempre a **clic derecho**, **clic central** o **`Espacio + Clic izquierdo`**. En herramienta `Orbit` (`Esc` o botón 0), el clic izquierdo sigue orbitando como hoy. Un trazo completo de `N` celdas al arrastrar debe consolidarse en **una sola entrada `WorldEdit`** al soltar el botón, nunca `N` pasos en la pila de `Undo`.
2. **Clics fantasma a través de capas flotantes (`#6`, `#7`, `#19`, `#27`, `#50`, `#53`, `#54`):**
   - Todo overlay sobre el visor (barra de herramientas, píldora, gizmo 3D, HUD inferior, *toasts*, menú radial `Q`, paleta `Ctrl+K`, popovers contextuales) registra su `Rect` o capa `egui` y bloquea `viewport_accepts_pointer` para no disparar trazos ni selecciones detrás.
3. **Empaquetado de `Vertex` en `view/render.rs` (`#26`, `#30`, `#35`, `#36`):**
   - Hoy `Vertex` ocupa `44 bytes` (`pos: [f32;3]`, `uv: [f32;2]`, `slot: [f32;4]`, `shade: f32`, `block: u32`). En vez de añadir múltiples `f32` por vértice, empaquetar `ao` (8 bits), `emissive` (8 bits), `face_normal_id` (8 bits) y `flags` (8 bits) en un único `u32` (`light_pack`) o combinar `ao * shade` manteniendo `emissive` en los bits altos de `block` / un `u32` adicional alineado a 48 bytes. Verificar ancho de banda con *DamagedHelmet* 256 y *Océano* 256.
4. **Escalado global (`#1`) frente a coordenadas de raycasting 3D y *scissor rects* (`#52`):**
   - `ctx.set_pixels_per_point` o el escalado de `Style` cambia puntos lógicos vs. píxeles físicos (`ppp`). Todo cálculo de `wgpu` (`set_viewport`, `set_scissor_rect` en la cortina Antes/Después y coordenadas NDC del rayo en `pick.rs` y gizmo `#19`) debe multiplicar/dividir explícitamente por `pixels_per_point` y probarse a `80 %`, `100 %` y `150 %`.
5. **Bote de pintura 3D (`#22`) en mundos grandes o abiertos:**
   - Un BFS sin cota sobre aire o terreno infinito congelaría la UI. Imponer siempre un límite duro configurable (`max_cells`, por defecto `4 096`, tope `32 768`), nunca inundar `BlockId::AIR` con el bote de reemplazo, y soportar restricción opcional al plano de la cara clicada (`hit.face`).
6. **Falsos positivos en el test anti-spanglish (`#9`):**
   - El test que audita literales fuera de `i18n.rs` debe ignorar bloques `#[cfg(test)]`, rutas de shaders WGSL, identificadores `minecraft:*`, nombres de iconos Phosphor y formatos numéricos (`"{:.1}"`), pero fallar ante cualquier etiqueta humana en `ui.label`, `ui.button`, `on_hover_text`, `Window::new` o `CollapsingHeader::new`.

---

## Mapa de archivos objetivo

| Archivo | Acción | Responsabilidad |
|---|---|---|
| `crates/cantera-core/src/lang.rs` | Crear | Carga de `assets/minecraft/lang/{en_us,es_es}.json` desde `.jar`/packs, fallback humano de `snake_case`, traducción de propiedades/valores e índice de búsqueda bilingüe (`#10`) |
| `crates/cantera-core/src/blocks.rs` | Modificar | Clasificación de familias de bloques para UI, predicado `is_emissive_block(&str) -> u8` (`#35`) y muestras representativas de `PRESETS` (`#47`) |
| `crates/cantera-core/src/lib.rs` | Modificar | Reexportar `lang::BlockNames` y utilidades de familias/emisión |
| `crates/cantera-world/src/edit.rs` | Modificar | Metadatos de resumen en `Edit` / `EditedWorld` (etiqueta de operación, conteo de celdas afectadas, lote transaccional de trazo continuo `#21` y salto múltiple en historial `#33`) |
| `crates/cantera-render/src/{mesh,gpu,raster,slice}.rs` | Modificar | Soporte de AO por vértice, emisión, ambientes de iluminación y fondo transparente en estudio fotográfico (`#35`, `#36`, `#38`, `#56`) y plano 2D texturizado rápido (`#31`) |
| `crates/cantera-gui/src/lib.rs` | Modificar | Registrar nuevos módulos (`ui`, `command_palette`, `toasts`, `workspaces`, `recent`) y documentar frontera `egui`/`wgpu` |
| `crates/cantera-gui/src/app.rs` | Refactorizar | Estado raíz `CanteraApp`, bucle principal de eventos/atajos globales y coordinación de trabajos; delega el pintado a `src/ui/*` |
| `crates/cantera-gui/src/i18n.rs` | Modificar | 100 % de cadenas EN/ES, glosario renovado (`#11`) y prueba automatizada de cobertura cero-spanglish (`#9`) |
| `crates/cantera-gui/src/theme.rs` | Modificar | 4 niveles de superficie (`#42`), 5 temas × 5 acentos (`#43`), escala global + 3 densidades (`#1`), cifras tabulares (`#58`) y tests WCAG |
| `crates/cantera-gui/src/settings.rs` | Modificar | Persistencia de escala, densidad, tema, acento, layout/workspaces (`#3`), anclaje de toolbar (`#6`), favoritos/recientes de bloques (`#15`) y proyectos recientes (`#44`) |
| `crates/cantera-gui/src/ui_kit.rs` | Modificar | Tarjetas flotantes esmeriladas con bisel (`#41`), *scrubby sliders* estilo Blender (`#47`), chips de estado (`#10`), `section` con icono Phosphor y animación (`#49`, `#58`) y estados vacíos ilustrados |
| `crates/cantera-gui/src/thumbs.rs` | Modificar | Caché compartida para Materiales, muestra activa, `BlockField`, Catálogo e ítems de contenedor, más miniaturas de proyectos recientes (`#44`, `#45`) |
| `crates/cantera-gui/src/tools.rs` | Modificar | Pincel volumétrico + `Alt+Rueda` (`#20`), trazo continuo con bloqueo de plano (`#21`), Línea/Muro elástico y Bote de pintura 3D (`#22`), rotación rápida `R` (`#28`) y manipuladores de selección (`#25`) |
| `crates/cantera-gui/src/workspaces.rs` | Crear | Definición y conmutación de *Workspaces*, estado de pliegue de paneles y Modo Zen (`#2`, `#3`) |
| `crates/cantera-gui/src/toasts.rs` | Crear | Cola lógica y temporización de notificaciones *Toast* apilables con acciones (`#50`) |
| `crates/cantera-gui/src/command_palette.rs` | Crear | Índice de comandos, bloques y coordenadas con coincidencia difusa sin `egui` (`#54`) |
| `crates/cantera-gui/src/view/camera.rs` | Modificar | Interpolación amortiguada (`#17`), Modo Vuelo `WASD` (`#18`), proyección Ortográfica + Gizmo cardinal (`#19`) y *Turntable* (`#34`) |
| `crates/cantera-gui/src/view/mesher.rs` | Modificar | Cálculo rápido de AO en los 4 vértices de cada quad (`#36`), bit emisivo (`#35`) y mallas fantasma ligeras para previsualizaciones (`#20`, `#23`) |
| `crates/cantera-gui/src/view/render.rs` | Modificar | Shaders WGSL con AO, emisión + pase *Bloom*, Fresnel en agua, 5 atmósferas, corte `Y` en vivo, Rayos X por bloque, destello de sección IA, rejilla infinita + cotas 3D, cajas con *depth test* y cortina Antes/Después (`#26`, `#30`, `#32`, `#35`–`#40`, `#52`) |
| `crates/cantera-gui/src/ui/mod.rs` (+ submódulos) | Crear | `top_bar.rs`, `left_panel.rs`, `materials.rs`, `bottom_panel.rs`, `toolbar.rs`, `block_field.rs`, `catalog.rs`, `export_hub.rs`, `welcome.rs`, `pie_menu.rs`, `hud.rs`, `blueprint.rs`, `photo_studio.rs`, `entity_editors.rs`, `terrain_map.rs`, `undo_strip.rs` |

---

## Matriz de trazabilidad completa (58 propuestas → 20 tareas)

| # | Propuesta (`docs/propuesta-mejoras-ui.md`) | Fase | Tarea |
|---:|---|---|---|
| — | Modularización previa de `app.rs` en `src/ui/*` | Fase 0 | **T0.1** |
| 1 | Escala global (`80–150 %`) y perfiles de densidad | Fase 1 | **T1.3** |
| 2 | Paneles plegables, límite `35 %` y modo Solo Visor (Zen) | Fase 1 | **T1.4** |
| 3 | Espacios de trabajo (*Workspaces*) y persistencia de layout | Fase 1 | **T1.4** |
| 4 | Zoom continuo de miniaturas (`20–72 px`) y Lista / Cuadrícula | Fase 2 | **T2.3** |
| 5 | Ventanas emergentes redimensionables y rejillas adaptativas | Fase 1 | **T1.5** |
| 6 | Barra de herramientas configurable en tamaño, orientación y anclaje | Fase 2 | **T2.4** |
| 7 | Píldora de opciones en un solo renglón con popover `▾` | Fase 2 | **T2.4** |
| 8 | Consola Python redimensionable, acoplable y con zoom de código | Fase 2 | **T2.4** |
| 9 | Eliminación total del «spanglish» (100 % en `i18n.rs` + test) | Fase 1 | **T1.1** |
| 10 | Nombres humanos oficiales de bloques (`lang/*.json`) y chips de estado | Fase 1 | **T1.2** |
| 11 | Glosario renovado de menús, herramientas y paneles | Fase 1 | **T1.1** |
| 12 | Panel izquierdo inteligente según contexto (`.glb` / `.py` / `.schem`) | Fase 1 | **T1.5** |
| 13 | Menú Archivo despejado y Hub visual de Exportación (`Ctrl+E`) | Fase 2 | **T2.5** |
| 14 | Acciones en línea en Materiales (cero saltos de lista) | Fase 2 | **T2.3** |
| 15 | Catálogo único de Bloques con familias, recientes y favoritos `★` | Fase 2 | **T2.2** |
| 16 | Barra superior en 3 zonas con estado del proyecto y Undo/Redo | Fase 1 | **T1.5** |
| 17 | Cámara con interpolación suave e inercia amortiguada (`~180 ms`) | Fase 4 | **T4.1** |
| 18 | Modo Vuelo en Primera Persona (`WASD` + Ratón / `V`) | Fase 4 | **T4.1** |
| 19 | Gizmo 3D cardinal interactivo y cambio Perspectiva / Ortográfica | Fase 4 | **T4.1** |
| 20 | Previsualización volumétrica 3D real del pincel + `Alt + Rueda` | Fase 4 | **T4.2** |
| 21 | Trazo continuo al arrastrar en Colocar, Pintar y Borrar (1 Undo) | Fase 4 | **T4.2** |
| 22 | Línea/Muro elástico (`Shift+Clic`) y Bote de pintura 3D (*Flood Fill*) | Fase 4 | **T4.2** |
| 23 | Fantasma 3D en vivo para Estampar plantillas, Formas y Caminos | Fase 4 | **T4.3** |
| 24 | Nodos 3D arrastrables en el visor para Curvas (*Sweep*) y Caminos | Fase 4 | **T4.3** |
| 25 | Selección elástica en vivo y manipuladores 3D (Estirar/Mover/Rotar/Clonar) | Fase 4 | **T4.3** |
| 26 | *Live Hover Link* bidireccional y modo Aislar / Rayos X en GPU | Fase 4 | **T4.4** |
| 27 | Menú radial rápido bajo el cursor (*Pie Menu* con `Q`) | Fase 4 | **T4.5** |
| 28 | Edición contextual rápida sobre bloques (`R` gira, `Alt+Clic` popover) | Fase 4 | **T4.3** |
| 29 | Mapa topográfico interactivo `160×160` en vivo en *Terreno…* y *Clima…* | Fase 4 | **T4.4** |
| 30 | Plano de corte `Y` en vivo en GPU y modo Guía capa por capa | Fase 4 | **T4.4** |
| 31 | Visor 2D interactivo tipo *Blueprint* a color en Inspección | Fase 4 | **T4.4** |
| 32 | Coreografía visual en vivo para Scripts Python y Puente IA (MCP) | Fase 4 | **T4.5** |
| 33 | Tira visual e interactiva del Historial (*Undo Timeline*) | Fase 4 | **T4.5** |
| 34 | Modo Presentación *Turntable* (`T`) con auto-ocultación de UI | Fase 4 | **T4.1** |
| 35 | Bloques emisivos con luz propia y pase opcional de *Bloom* en `wgpu` | Fase 3 | **T3.2** |
| 36 | Oclusión ambiental (AO) suave por vértice en mallado | Fase 3 | **T3.1** |
| 37 | Agua y cristal con reflejo Fresnel, brillo solar y ondas sutiles | Fase 3 | **T3.2** |
| 38 | 5 preajustes de atmósfera e iluminación (incl. Noche y Maqueta/Clay) | Fase 3 | **T3.2** |
| 39 | Contornos 3D con *depth test*, líneas ocultas punteadas y *corner brackets* | Fase 3 | **T3.3** |
| 40 | Rejilla de suelo infinita por shader (chunks `16×16`) y cotas 3D | Fase 3 | **T3.3** |
| 41 | Tarjetas flotantes con efecto cristal esmerilado, bisel y sombras suaves | Fase 2 | **T2.1** |
| 42 | Sistema de superficies con 4 niveles de elevación cromática | Fase 2 | **T2.1** |
| 43 | Galería de 5 temas visuales y 5 colores de acento | Fase 2 | **T2.1** |
| 44 | Pantalla de bienvenida con acciones rápidas y Proyectos recientes ilustrados | Fase 2 | **T2.5** |
| 45 | Miniaturas isométricas 3D reales en Materiales y muestra activa | Fase 2 | **T2.2** |
| 46 | Widget visual `BlockField` (miniatura + autocompletado + catálogo + gotero) | Fase 2 | **T2.2** |
| 47 | Tarjetas visuales de Paletas y controles *Scrubby Sliders* con chips | Fase 2 | **T2.5** |
| 48 | Editores visuales diegéticos para Carteles (WYSIWYG) y Cofres (`9×3`) | Fase 2 | **T2.5** |
| 49 | Micro-animaciones fluidas (`120–180 ms`) en paneles, tabs y barras | Fase 4 | **T4.5** |
| 50 | Notificaciones *Toast* apilables, temporizadas y con botones de acción | Fase 4 | **T4.5** |
| 51 | *Drag & Drop* reactivo a pantalla completa con zonas contextuales | Fase 4 | **T4.5** |
| 52 | Cortina comparadora interactiva «Modelo 3D Original vs. Bloques» | Fase 3 | **T3.3** |
| 53 | HUD flotante de inspección bajo el cursor (miniatura, estado y `X,Y,Z`) | Fase 4 | **T4.2** |
| 54 | Paleta de comandos universal (`Ctrl+K`) con búsqueda difusa | Fase 4 | **T4.5** |
| 55 | Modo Supervivencia en Materiales (Stacks, Shulkers, familias y checklist) | Fase 2 | **T2.3** |
| 56 | Estudio fotográfico en *Capturar imagen…* con previsualización y portapapeles | Fase 3 | **T3.4** |
| 57 | Cursores contextuales dinámicos y distintivos discretos de atajos | Fase 4 | **T4.2** |
| 58 | Tipografía con cifras tabulares, scrollbars finas y estados vacíos ilustrados | Fase 1 | **T1.3** |

---

## Grafo de dependencias y paralelización

```mermaid
flowchart TD
    T01["T0.1 Modularización de app.rs → src/ui/*"]
    T11["T1.1 i18n 100% + Glosario (#9, #11)"]
    T12["T1.2 BlockNames lang/*.json + chips (#10)"]
    T13["T1.3 Escala, densidad y cifras tabulares (#1, #58)"]
    T14["T1.4 Paneles plegables, Zen y Workspaces (#2, #3)"]
    T15["T1.5 TopBar 3 zonas, Panel izq contextual y ventanas (#5, #12, #16)"]

    T21["T2.1 4 superficies, 5 temas × 5 acentos, cristal (#41-#43)"]
    T22["T2.2 Thumbs en UI, Catálogo único y BlockField (#15, #45, #46)"]
    T23["T2.3 Materiales pro: inline, zoom, Stacks y checklist (#4, #14, #55)"]
    T24["T2.4 Toolbar acoplable, píldora 1 fila y consola Python (#6-#8)"]
    T25["T2.5 Hub Exportar, Bienvenida, Scrubby Sliders y Carteles/Cofres (#13, #44, #47, #48)"]

    T31["T3.1 Ambient Occlusion por vértice (#36)"]
    T32["T3.2 Emisivos + Bloom, Fresnel y 5 atmósferas (#35, #37, #38)"]
    T33["T3.3 Líneas 3D con depth, rejilla infinita y cortina Antes/Después (#39, #40, #52)"]
    T34["T3.4 Estudio fotográfico en vivo + portapapeles (#56)"]

    T41["T4.1 Cámara suave, Vuelo WASD, Gizmo N/S/E/O y Turntable (#17-#19, #34)"]
    T42["T4.2 Pincel 3D, trazo continuo, Línea/FloodFill, HUD y cursores (#20-#22, #53, #57)"]
    T43["T4.3 Fantasmas 3D, nodos arrastrables, manipuladores selección y tecla R (#23-#25, #28)"]
    T44["T4.4 Hover Rayos X, mapa Terreno vivo, Corte Y y Blueprint 2D (#26, #29-#31)"]
    T45["T4.5 Pie Menu Q, Ctrl+K, Toasts, Drag&Drop, Historial y coreografía IA (#27, #32, #33, #49-#51, #54)"]

    T01 --> T11 & T12 & T13
    T11 & T13 --> T14 --> T15
    T12 & T15 --> T21 --> T22
    T22 --> T23 & T24 & T25
    T01 --> T31 --> T32 --> T33 --> T34
    T32 --> T34
    T21 & T33 --> T41 --> T42 --> T43
    T23 & T32 --> T44
    T24 & T41 --> T45
```

> **Paralelismo recomendado:** tras completar **T0.1**, la rama de **Shaders y Render (`T3.1`–`T3.3`)** puede avanzar en paralelo con **Fase 1 (`T1.1`–`T1.5`)** y **Fase 2 (`T2.1`–`T2.5`)**, ya que tocan archivos disjuntos (`view/{mesher,render}.rs` y `cantera-render` frente a `theme.rs`, `i18n.rs` y `src/ui/*`).

---

## Fase 0 — Preparación arquitectónica

### Tarea 0.1: Partición limpia de `app.rs` en submódulos `src/ui/*`

**Propuestas preparadas:** base estructural para `#1`–`#58`.

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/mod.rs`, `ui/top_bar.rs`, `ui/left_panel.rs`, `ui/materials.rs`, `ui/bottom_panel.rs`, `ui/overlays.rs`, `ui/dialogs.rs`
- Modificar: `crates/cantera-gui/src/app.rs`, `crates/cantera-gui/src/lib.rs`

**Interfaces:**
- `CanteraApp` mantiene sus campos (`pub(crate)` para submódulos de `crate::ui`) y sus métodos de dominio/trabajos; los métodos de pintado `egui` se mueven 1:1 sin alterar comportamiento a `impl CanteraApp` repartidos por `src/ui/*.rs`.
- Actualizar el comentario de cabecera de `crates/cantera-gui/src/lib.rs` para reflejar que `app`, `ui`, `theme`, `ui_kit`, `thumbs` y `view::render` contienen código `egui`/`wgpu`, mientras el resto permanece libre de dependencias gráficas.

- [ ] **Paso 1:** mover bloques cohesivos de `app.rs` a `ui/{top_bar,left_panel,materials,bottom_panel,overlays,dialogs}.rs` manteniendo visibilidad `pub(crate)` donde haga falta y dejando `app.rs` por debajo de `1 800` líneas (estado, ciclo de vida, carga/guardado, workers y pruebas de integración).
- [ ] **Paso 2:** ejecutar `cargo test --workspace --offline -j 2` y `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` comprobando cero cambios funcionales y cero warnings de código muerto.
- [ ] **Paso 3:** commit `refactor(gui): split app.rs rendering into src/ui submodules`.

---

## Fase 1 — Base limpia, nombres humanos e interfaz adaptable (`#1–#3, #5, #9–#12, #16, #58`)

### Tarea 1.1: Eliminación total del «spanglish» y glosario renovado (`#9`, `#11`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/i18n.rs`, `crates/cantera-gui/src/tools.rs`, `crates/cantera-gui/src/app.rs`, `crates/cantera-gui/src/ui/*.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/i18n.rs`

**Interfaces:**
- Añadir en `Strings` todas las entradas faltantes (~75 claves: `longest_side`, `hollow`, `solid`, `shell`, `palette_label`, `bundled`, `replace_btn`, `exclude_btn`, `highlight_btn`, `brush_label`, `mirror_label`, `output_log`, `diagnostics`, `discard_edits_title`, `sampling_surface`, filtros de `rfd::FileDialog`, nombres de `Tool::label(self, s: &Strings)`, etc.).
- Aplicar la tabla completa del **Glosario renovado (`#11`)** en `ES` y `EN`:
  - `Origen y conversión` / `Script activo` / `Propiedades de construcción`
  - `Lado mayor`, `Bloque único` (hint `Auto: igualar colores`), `Relleno interior` (hint `Auto: bloque dominante`)
  - `Trazar camino` (`Road Path`), `Estampar plantilla` (`Stamp Template`), `Clima y desgaste…` (`Weathering…`), `Generar forma…` (`Build Shape…`)
  - Unificar `Review` + `Checks` en **`Diagnóstico`** (`Diagnostics`); `Inspección` → **`Capas`** / **`Plano de corte`**; `Output` → **`Registro`** (`Output Log`); `Piezas Structure Block (.nbt, 48³)…`; `Puente IA (MCP)…` y `Cambios manuales`.
- Reemplazar `Tool::ALL: [(Tool, &'static str); 8]` por `Tool::ALL: [Tool; 8]` + `pub fn label(self, s: &Strings) -> &'static str`.

- [ ] **Paso 1: pruebas que fallan** en `i18n.rs`:
  - `all_strings_non_empty_and_translated`: verifica por reflexión/macro de campos que ningún campo de `EN` ni `ES` esté vacío y que términos prohibidos en `ES` (`"Replace"`, `"Brush"`, `"Checks"`, `"Output"`, `"Longest side"`, `"Paste"`) no aparezcan en `ES`.
  - `no_hardcoded_ui_literals_outside_i18n`: escanea los `.rs` de `crates/cantera-gui/src/` (excluyendo `i18n.rs` y bloques `#[cfg(test)]`) buscando llamadas `ui.label("…")`, `ui.button("…")`, `ui.checkbox(_, "…")`, `.on_hover_text("…")`, `Window::new("…")`, `CollapsingHeader::new("…")` con literales alfabéticos crudos.
- [ ] **Paso 2:** correr `cargo test -p cantera-gui i18n` → falla listando los ~70 literales actuales.
- [ ] **Paso 3:** migrar todos los textos a `i18n.rs`, aplicar el glosario `#11` y unificar la pestaña duplicada `Review`/`Checks` en `Diagnóstico`.
- [ ] **Paso 4:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings` y `cargo test --workspace --offline -j 2` en verde.
- [ ] **Paso 5:** commit `feat(gui): complete ES/EN i18n coverage and unified UI glossary`.

---

### Tarea 1.2: Nombres humanos oficiales de bloques y estados en chips (`#10`)

**Archivos:**
- Crear: `crates/cantera-core/src/lang.rs`
- Modificar: `crates/cantera-core/src/catalog.rs`, `crates/cantera-core/src/lib.rs`, `crates/cantera-gui/src/ui_kit.rs`, `crates/cantera-gui/src/ui/{materials,dialogs,overlays}.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-core/src/lang.rs`

**Interfaces:**
- Produce en `cantera-core::lang`:
  - `pub enum UiLang { En, Es }`
  - `pub struct BlockNames` cargado junto con `BlockCatalog::from_client` leyendo `assets/minecraft/lang/en_us.json` y `assets/minecraft/lang/es_es.json` (si existen en los `.jar` o *resource packs*, ganando el pack superior; `es_mx.json` como respaldo opcional si falta `es_es.json`).
  - `pub fn display_block(&self, id: &str, lang: UiLang) -> String`: busca `"block.minecraft.<base>"`; si no hay `.jar` o falta la clave, humaniza `snake_case` (`waxed_weathered_cut_copper_stairs` → `"Waxed Weathered Cut Copper Stairs"` en EN / tabla compacta de raíces comunes o formato limpio sin guiones bajos en ES).
  - `pub fn display_item(&self, id: &str, lang: UiLang) -> String`, `pub fn display_dye(color: &str, lang: UiLang) -> &'static str`, `pub fn display_banner_pattern(code: &str, lang: UiLang) -> String`.
  - `pub fn state_chips<'a>(&self, full_id: &'a str, lang: UiLang) -> Vec<StateChip>`: separa `[facing=east,half=bottom,waterlogged=true]` en chips concisos (`Este`, `Inferior`, `Acuoso` / `East`, `Bottom`, `Waterlogged`), ocultando propiedades en su valor trivial por defecto (`waterlogged=false`, `powered=false`) salvo en el inspector detallado.
  - `pub fn matches_query(&self, full_id: &str, query: &str, lang: UiLang) -> bool`: coincidencia insensible a mayúsculas y tildes (`á→a`, etc.) tanto contra el `id` técnico (`stone_bricks`) como contra el nombre humano (`ladrillos de piedra`).
- Produce en `ui_kit.rs`: `pub fn block_label_with_chips(ui: &mut Ui, pal: &Palette, name: &str, chips: &[StateChip])`.

- [ ] **Paso 1: pruebas que fallan** en `cantera-core/src/lang.rs`:
  - `reads_en_and_es_names_from_fake_jar_and_pack_override`: `.jar` sintético con `block.minecraft.stone_bricks` en `en_us.json` y `es_es.json`, sobrescrito por un pack.
  - `fallback_humanizes_snake_case_without_jar`: sin `.jar`, `minecraft:polished_blackstone_bricks` → `"Polished Blackstone Bricks"`.
  - `parses_state_chips_and_hides_false_defaults`: `oak_stairs[facing=north,half=top,waterlogged=false]` produce chips `Norte` y `Superior` en `Es`.
  - `bilingual_accent_insensitive_search`: buscar `"escalera cobre"` o `"cut_copper"` encuentra `cut_copper_stairs` con `es_es.json` cargado.
- [ ] **Paso 2:** `cargo test -p cantera-core lang` → falla.
- [ ] **Paso 3:** implementar `lang.rs`, adjuntar `Arc<BlockNames>` a `BlockCatalog`, y sustituir `short_id` en Materiales, selectores, toasts y editores de entidades (tintes y motivos de estandarte) dejando el ID técnico completo en el tooltip secundario monoespaciado.
- [ ] **Paso 4:** pruebas de workspace en verde + prueba `#[ignore]` con `CANTERA_TEST_JAR`.
- [ ] **Paso 5:** commit `feat(core,gui): localized human block names and state property chips`.

---

### Tarea 1.3: Escala global, perfiles de densidad, cifras tabulares y micro-detalles (`#1`, `#58`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/theme.rs`, `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/ui_kit.rs`, `crates/cantera-gui/src/app.rs`, `crates/cantera-gui/src/ui/*.rs`
- Pruebas: `#[cfg(test)]` en `theme.rs`, `settings.rs` y `ui_kit.rs`

**Interfaces:**
- En `theme.rs`:
  - `pub enum Density { Compact, #[default] Normal, Comfortable }` (multiplicadores de espaciado/padding `0.82`, `1.0`, `1.20`).
  - `pub const SCALE_MIN: f32 = 0.80; pub const SCALE_MAX: f32 = 1.50; pub const SCALE_STEP: f32 = 0.10;`
  - `pub fn apply(ctx: &egui::Context, style_cfg: AppearanceConfig)` que escala proporcionalmente `TextStyle` (`Heading`, `Body`, `Button`, `Small`, `Monospace`), `item_spacing`, `button_padding`, `interact_size`, radios de esquina y configura barras de desplazamiento finas auto-ocultables (`style.spacing.scroll = ScrollStyle::floating()` con grosor `6 px`). Se invoca **solo** al arrancar o cuando cambia `AppearanceConfig`.
  - Familia/helper `ui_kit::num_text(s: impl Into<String>) -> RichText` para contadores, coordenadas, porcentajes y tiempos que garantiza ancho fijo por dígito (usando dígitos tabulares / fuente monoespaciada métrica armonizada para evitar vibración horizontal).
- En `ui_kit.rs`:
  - Extender `section` con parámetro `icon_glyph: Option<&str>` para cabeceras colapsables con icono Phosphor.
  - `pub fn empty_state(ui: &mut Ui, pal: &Palette, glyph: &str, title: &str, hint: &str)` para pestañas sin datos (*Diagnóstico*, *Inspección*, *Materiales*).
- En `Settings`: `pub ui_scale: f32` (default `1.0`) y `pub density: Density`.
- Atajos globales en `app.rs`: `Ctrl +` / `Ctrl =` (`+10 %`), `Ctrl -` (`-10 %`), `Ctrl 0` (`100 %`), más controles en *Ajustes → Apariencia*.

- [ ] **Paso 1: pruebas que fallan**:
  - `scale_clamps_and_scales_fonts_and_spacing`: verifica que a `0.80`, `1.0` y `1.50` `Body` y `item_spacing` escalan monotónicamente y se acotan a `[0.80, 1.50]`.
  - `old_settings_default_to_normal_density_and_unit_scale`: JSON antiguo carga `ui_scale == 1.0` y `density == Density::Normal`.
  - `tabular_numbers_keep_constant_advance_width`: `"1 111"` y `"8 888"` medidos en un `egui::Context` con `num_text` producen el mismo ancho en píxeles (`±0.1 px`).
- [ ] **Paso 2:** correr `cargo test -p cantera-gui` → fallan.
- [ ] **Paso 3:** implementar escalado, densidad, scrollbars flotantes finas, `num_text`, iconos Phosphor en secciones y estados vacíos ilustrados; verificar que el raycasting del visor usa `ctx.pixels_per_point()` sin desviación a `125 %` y `150 %`.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): global UI scale, density profiles, tabular numbers and empty states`.

---

### Tarea 1.4: Paneles plegables, Modo Zen y Espacios de trabajo (`#2`, `#3`)

**Archivos:**
- Crear: `crates/cantera-gui/src/workspaces.rs`
- Modificar: `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/app.rs`, `crates/cantera-gui/src/ui/{top_bar,left_panel,materials,bottom_panel}.rs`
- Pruebas: `#[cfg(test)]` en `workspaces.rs`

**Interfaces:**
- `pub struct PanelLayout { pub left_open: bool, pub right_open: bool, pub bottom_open: bool, pub left_width: f32, pub right_width: f32, pub bottom_height: f32 }`
- `pub enum WorkspacePreset { Conversion3D, Building, ScriptingAi, Presentation }` con `pub fn default_layout(self) -> PanelLayout`.
- `pub fn max_side_panel_width(window_width: f32) -> f32`: devuelve `(window_width * 0.35).max(220.0)` para que ningún panel lateral supere el `35 %` de la ventana.
- Estado efímero `zen_mode: bool` en `CanteraApp`: `Tab` (cuando ningún `TextEdit` tiene foco) o `F11` pliega/restaura los 3 paneles de golpe dejando el `100 %` al visor 3D.
- Atajos `Ctrl+1` (panel izquierdo), `Ctrl+2` (panel derecho), `Ctrl+3` (panel inferior) y botones `⟨` / `⟩` / `⌄` en encabezados + pestañas finas de reapertura pegadas al borde cuando están plegados, animados con `ctx.animate_bool_with_time(..., 0.16)`.
- Persistencia de `layout: PanelLayout` y `workspace: WorkspacePreset` en `Settings`.

- [ ] **Paso 1: pruebas que fallan** en `workspaces.rs`:
  - `max_width_caps_at_35_percent`: en ventana de `1200 px` el tope es `420 px`; en `900 px` es `315 px`.
  - `zen_toggle_restores_previous_panel_states`: abrir solo izquierdo+derecho → activar Zen → salir de Zen restaura exactamente izquierdo+derecho (sin abrir el inferior).
  - `workspace_presets_configure_expected_panels` y roundtrip JSON en `Settings`.
- [ ] **Paso 2:** `cargo test -p cantera-gui workspaces` → falla.
- [ ] **Paso 3:** implementar `workspaces.rs`, animar apertura/cierre de paneles en `egui::SidePanel` / `TopBottomPanel`, añadir conmutador de *Workspaces* y controles de pliegue.
- [ ] **Paso 4:** pruebas y revisión en ventana de `900×640` y `1920×1080`.
- [ ] **Paso 5:** commit `feat(gui): collapsible panels, 35% cap, Zen mode and persistent workspaces`.

---

### Tarea 1.5: Barra superior en 3 zonas, panel izquierdo contextual y ventanas redimensionables (`#5`, `#12`, `#16`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/ui/{top_bar,left_panel,dialogs}.rs`, `crates/cantera-gui/src/state.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `ui/left_panel.rs` y `ui/dialogs.rs`

**Interfaces:**
- `pub enum SourceContext { Empty, Mesh3d, PythonScript, VoxelBuild }`: derivado automáticamente del archivo activo (`.glb/.gltf/.obj/.stl` → `Mesh3d`; `.py` → `PythonScript`; `.schem/.litematic/.cantera` sin malla o terreno nuevo → `VoxelBuild`).
  - `Mesh3d`: controles de tamaño, orientación, relleno, paleta y versión.
  - `PythonScript`: botón Ejecutar/Recargar, interruptor Auto-recarga, lista de módulos vigilados, tiempo de la última ejecución, semilla/parámetros detectados y contador de ediciones manuales superpuestas.
  - `VoxelBuild`: dimensiones actuales `X×Y×Z`, volumen no vacío, desplazamiento de origen, versión objetivo y accesos directos a *Terreno*, *Clima* y *Compactar*.
- Barra superior en 3 columnas equilibradas (`egui::Sides` o layout de 3 zonas):
  - **Izquierda:** logo + menús + botones icono `Deshacer` / `Rehacer` con tooltip descriptivo del último paso + selector compacto de *Workspace*.
  - **Centro:** chip del proyecto (`nombre_archivo`, badge `GLB` / `PY` / `SCHEM` / `CANTERA`, punto naranja `•` cuando `has_unsaved_changes()`).
  - **Derecha:** indicador vivo del Puente IA (MCP), botón icono de *Captura rápida* y único `ui_kit::primary_button` **Exportar…**.
- Ventanas emergentes (`shape`, `terrain`, `weather`, `render`, `road`, `paste`, `stats`, `entity`): cambiar `.resizable(false)` por `.resizable(true)` con `.min_size(...)`, eliminar topes fijos `max_height(120.0)` y usar `pub fn adaptive_columns(available_width: f32, cell_width: f32, spacing: f32) -> usize` (mínimo `1`).

- [ ] **Paso 1: pruebas que fallan**:
  - `source_context_matches_loaded_input`: `.glb` → `Mesh3d`, `.py` → `PythonScript`, `.schem` → `VoxelBuild`.
  - `adaptive_columns_scales_with_width`: para celdas de `40 px` + `6 px` spacing, `200 px → 4 cols`, `480 px → 10 cols`, `20 px → 1 col`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` → fallan.
- [ ] **Paso 3:** implementar la barra superior en 3 zonas, el panel izquierdo contextual y la redimensión libre de todas las ventanas emergentes.
- [ ] **Paso 4:** verificar que ningún texto se solapa a `960 px` de ancho (la píldora central trunca con elipsis limpia si falta espacio).
- [ ] **Paso 5:** commit `feat(gui): 3-zone top bar, context-aware left panel and resizable dialogs`.

---

## Fase 2 — Componentes visuales y acabado estético UI (`#4, #6–#8, #13–#15, #41–#48, #55`)

### Tarea 2.1: Superficies de 4 niveles, galería de temas/acentos y tarjetas de cristal esmerilado (`#41`, `#42`, `#43`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/theme.rs`, `crates/cantera-gui/src/ui_kit.rs`, `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/ui/dialogs.rs`
- Pruebas: `#[cfg(test)]` en `theme.rs`

**Interfaces:**
- Ampliar `ThemePreset`: `WarmDark` (actual), `CreamLight` (actual), `CoolSlate`, `OledBlack`, `SandLight` (conservando alias serde para `"Dark"` → `WarmDark` y `"Light"` → `CreamLight`).
- Nuevo `AccentPreset`: `Terracotta` (`#d97742`, default), `Emerald`, `Amber`, `Cobalt`, `Coral`.
- Ampliar `Palette` con los 4 niveles de elevación cromática:
  - `bg_sunken` (campos de entrada, pozos de scroll, barra inferior de estado)
  - `panel_base` (paneles acoplados)
  - `card_elevated` (tarjetas flotantes, cabeceras activas, popovers, diálogos)
  - `accent_soft` (fondo tintado al `14–18 %` para chips, filas seleccionadas y badges)
  - `accent_rgb_norm(&self) -> [f32; 3]` para enviar el color de acento activo al resaltado 3D del shader en `view/render.rs`.
- Actualizar `ui_kit::floating` (`#41`): relleno `card_elevated` con opacidad configurable (`88 % – 96 %`, default `93 %`), trazo exterior `border`, bisel interior luminoso de `1 px` en el borde superior (`Color32::from_white_alpha(20)` en temas oscuros), `Shadow { offset: [0, 6], blur: 18, spread: 0, ... }` y animación suave de aparición (`140 ms`).

- [ ] **Paso 1: pruebas que fallan** en `theme.rs`:
  - `all_25_theme_accent_combinations_meet_wcag`: recorre los `5 × 5` pares `(ThemePreset, AccentPreset)` exigiendo ratios WCAG `≥ 4.5` para texto principal sobre los 3 fondos (`bg_sunken`, `panel_base`, `card_elevated`), `≥ 4.5` para `accent_text/accent`, y `≥ 3.0` para `text_weak/panel_base`.
  - `legacy_dark_and_light_serde_strings_deserialize`: `"Dark"` y `"Light"` siguen cargando sin error.
- [ ] **Paso 2:** `cargo test -p cantera-gui theme` → falla.
- [ ] **Paso 3:** implementar las 5 paletas, los 5 acentos, los 4 niveles de superficie, el acabado esmerilado con bisel en `ui_kit::floating`, el envío de `accent_rgb_norm` al shader y el selector visual de muestras en *Ajustes → Apariencia*.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): 4-level surface hierarchy, 5 themes x 5 accents and frosted cards`.

---

### Tarea 2.2: Miniaturas isométricas 3D en toda la UI, Catálogo único con Favoritos y widget `BlockField` (`#15`, `#45`, `#46`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/catalog.rs`, `crates/cantera-gui/src/ui/block_field.rs`
- Modificar: `crates/cantera-gui/src/thumbs.rs`, `crates/cantera-gui/src/settings.rs`, `crates/cantera-core/src/blocks.rs`, `crates/cantera-gui/src/ui/{materials,toolbar,left_panel,dialogs}.rs`
- Pruebas: `#[cfg(test)]` en `ui/catalog.rs` y `ui/block_field.rs`

**Interfaces:**
- Clasificación limpia de familias `pub enum BlockFamily { All, Stone, Wood, Copper, BrickTerracotta, Colored, Glass, Light, Nature, RedstoneUtility, SlabsStairs, Other }` con etiqueta traducida e icono Phosphor (adiós al `format!("{:?}", category)`).
- En `Settings`: `pub favorite_blocks: Vec<String>` y `pub recent_blocks: Vec<String>` (LRU acotado a 16).
- **Catálogo único de Bloques (`ui/catalog.rs`, `#15`):** reemplaza las dos ventanas separadas (`Choose a block` y `Replace`). Sirve cualquier `CatalogTarget` (`ActiveBrush`, `ReplaceMaterial { from }`, `FieldBinding(FieldId)`). Incluye:
  - Barra de búsqueda instantánea bilingüe (`BlockNames::matches_query`),
  - Tira fija de **Favoritos (`★`) y Recientes**,
  - Chips de `BlockFamily` con icono,
  - Selector visual de propiedades del estado (`facing`, `half`, `type`, `axis`, `open`, `lit`) con vista previa 3D actualizada en vivo.
- **Miniaturas 3D reales (`#45`):** sustituir `paint_swatch` plano 2D en Materiales y en el botón de bloque activo por `Thumbs::get`, usando el color promedio como placeholder instantáneo solo durante el primer frame mientras el hilo de `Thumbs` rasteriza el isométrico `64×64`; al pasar el ratón, tooltip con miniatura ampliada a `128×128 px`, nombre traducido, chips de estado e ID técnico.
- **Widget `BlockField` (`ui/block_field.rs`, `#46`):**
  - `pub fn block_field(ui: &mut Ui, state: &mut BlockFieldCtx, value: &mut String, allow_empty_hint: Option<&str>) -> BlockFieldResponse`
  - Compuesto por: miniatura 3D (`24 px`) + caja con autocompletado desplegable (top 8 coincidencias con icono y navegación `↑/↓/Enter`) + botón icono *Abrir Catálogo* + botón icono *Cuentagotas 3D* + botón `×` cuando es opcional.
  - Sustituye todos los `TextEdit::singleline` de bloques en *Conversión*, *Generar forma…*, *Terreno…*, *Trazar camino* y *Clima*.

- [ ] **Paso 1: pruebas que fallan**:
  - `favorites_toggle_and_recent_lru_caps_at_16`: añadir/quitar favorito y empujar 20 bloques recientes conserva los 16 últimos sin duplicados.
  - `autocomplete_ranks_prefix_before_substring_bilingually`: escribir `"stone"` o `"piedra"` prioriza prefijos exactos antes que coincidencias internas.
  - `catalog_cancels_pending_thumbs_on_family_or_query_change`: cambiar chip de familia incrementa `generation` en `Thumbs`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` → fallan.
- [ ] **Paso 3:** implementar `catalog.rs`, `block_field.rs` e integrar `Thumbs` en Materiales y muestra activa; eliminar las viejas ventanas duplicadas `replace_window` y `active_picker`.
- [ ] **Paso 4:** medir con `CANTERA_FPS=1` abriendo el Catálogo sobre *DamagedHelmet* 64 → pico `≤ 16 ms`.
- [ ] **Paso 5:** commit `feat(gui): unified 3D block catalog with favorites and BlockField widget`.

---

### Tarea 2.3: Panel de Materiales profesional — zoom, acciones inline sin saltos y Modo Supervivencia (`#4`, `#14`, `#55`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/ui/materials.rs`, `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/project_file.rs`
- Pruebas: `#[cfg(test)]` en `ui/materials.rs`

**Interfaces:**
- `pub enum MaterialViewMode { List, Grid }` y `swatch_size: f32` (`20.0..=72.0`, persistidos en `Settings`). Aplicados también al Catálogo de Bloques (`#4`).
- `pub enum QuantityUnit { Blocks, Stacks64, Shulkers1728 }` con formateador puro:
  - `Blocks`: `"3 500"`
  - `Stacks64`: `"54 st + 44"` (respetando tamaño de stack `16` para carteles/estandartes si aplica, `64` resto)
  - `Shulkers1728`: `"2 sh + 1 st + 16"` (`1 shulker = 27 × stack`).
- **Acciones inline (`#14`):** eliminar el recuadro superior que desplazaba el buscador al seleccionar una fila. Cada fila (o celda en modo Mosaico) reserva/superpone en hover o selección sus 3 botones icono compactos (*Resaltar / Aislar*, *Reemplazar*, *Excluir*) y menú contextual de clic derecho (*Copiar ID*, *Usar en pincel*, *Añadir a favoritos*). Cero desplazamiento vertical de la lista.
- **Agrupación y Checklist (`#55`):** interruptor *Agrupar por familia* (secciones colapsables con subtotal de familia) e interruptor *Checklist de obra* (casilla de completado por material guardada en el archivo `.cantera` con `#[serde(default)]` + barra de progreso total de bloques reunidos arriba del panel).

- [ ] **Paso 1: pruebas que fallan** en `ui/materials.rs`:
  - `formats_quantities_in_blocks_stacks_and_shulkers`: `0`, `64`, `100`, `1728`, `3500` y carteles (`stack = 16`).
  - `family_grouping_sums_match_total_blocks`: la suma de subtotales por familia coincide exactamente con el total del mundo.
  - `checklist_progress_persists_in_project_roundtrip`: guardar y reabrir un proyecto conserva los bloques marcados como completados.
- [ ] **Paso 2:** `cargo test -p cantera-gui materials` → falla.
- [ ] **Paso 3:** implementar zoom `20–72 px`, modo Lista/Cuadrícula virtualizado (`ScrollArea::show_rows` en lista y filas de mosaico virtualizadas para no instanciar miles de widgets fuera de vista), acciones inline, unidades Supervivencia, agrupación y checklist.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): inline material actions, thumbnail zoom, grid mode and survival units`.

---

### Tarea 2.4: Barra de herramientas acoplable, píldora de 1 renglón y consola Python acoplable (`#6`, `#7`, `#8`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/toolbar.rs`
- Modificar: `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/ui/{bottom_panel,dialogs}.rs`, `crates/cantera-gui/src/panels/agent.rs`
- Pruebas: `#[cfg(test)]` en `ui/toolbar.rs`

**Interfaces:**
- `pub enum ToolbarSize { Small28, Medium36, Large44 }`
- `pub enum ToolbarDock { LeftVertical, TopHorizontal, BottomCenterDock }`
- `pub struct ToolbarConfig { pub size: ToolbarSize, pub dock: ToolbarDock, pub show_labels: bool, pub show_shortcut_badges: bool }` en `Settings`.
- Arrastre desde el tirador de `tool_rail` acopla magnéticamente la barra al borde más cercano del rectángulo del visor (`nearest_dock(drop_pos, viewport_rect) -> ToolbarDock`).
- **Píldora compacta de 1 renglón (`#7`):** muestra en una sola línea esbelta el control inmediato de la herramienta activa (forma+radio del pincel y chips `X|Y|Z` de simetría, o medidas `X×Y×Z` + botón *Rellenar/Vaciar* en selección) y agrupa coordenadas exactas `Desde/Hasta`, opciones de ancla de plantilla y ajustes avanzados dentro de un botón popover `▾`.
- **Consola Python flexible (`#8`):**
  - Tamaño de fuente monoespaciada ajustable (`11.0..=20.0 px`, persistido en `Settings`, modificable con botones `A-`/`A+` o `Ctrl + Rueda` cuando el puntero está sobre el editor).
  - El editor usa `ui.available_size()` libremente en vez de `desired_rows(8)` fijo.
  - Botón *Acoplar abajo / Desacoplar ventana* (`docked_console: bool` en `Settings`) que mueve la consola entre ventana flotante redimensionable y cuarta pestaña del panel inferior (*Diagnóstico · Inspección · Registro · Consola Python*).

- [ ] **Paso 1: pruebas que fallan** en `ui/toolbar.rs`:
  - `nearest_dock_snaps_to_left_top_and_bottom_edges`: puntos cercanos a cada borde del `Rect` eligen el `ToolbarDock` esperado.
  - `console_font_zoom_clamps_between_11_and_20`.
- [ ] **Paso 2:** `cargo test -p cantera-gui toolbar` → falla.
- [ ] **Paso 3:** implementar `ui/toolbar.rs`, la píldora condensada con popover `▾` y el modo acoplado/flotante + zoom de la consola Python.
- [ ] **Paso 4:** verificar en ventana de `900 px` que barra y píldora nunca colisionan en ninguno de los 3 anclajes.
- [ ] **Paso 5:** commit `feat(gui): dockable configurable toolbar, single-row options pill and dockable Python console`.

---

### Tarea 2.5: Hub visual de Exportación, Bienvenida con Recientes, *Scrubby Sliders* y Editores diegéticos de Carteles y Cofres (`#13`, `#44`, `#47`, `#48`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/export_hub.rs`, `crates/cantera-gui/src/ui/welcome.rs`, `crates/cantera-gui/src/ui/entity_editors.rs`
- Modificar: `crates/cantera-gui/src/settings.rs`, `crates/cantera-gui/src/ui_kit.rs`, `crates/cantera-core/src/blocks.rs`, `crates/cantera-gui/src/ui/{top_bar,left_panel,dialogs}.rs`
- Pruebas: `#[cfg(test)]` en `ui/export_hub.rs`, `ui/welcome.rs` y `ui/entity_editors.rs`

**Interfaces:**
- **Menú `Archivo` limpio + Hub de Exportación (`#13`):**
  - `Archivo` queda en: *Abrir… (`Ctrl+O`)*, *Recientes ▸*, *Guardar (`Ctrl+S`)*, *Guardar como…*, **Exportar… (`Ctrl+E`)**, *Capturar imagen… (`Ctrl+Shift+P`)*, *Ajustes…*.
  - `ExportHub` presenta 6 tarjetas grandes ilustradas con icono Phosphor, descripción breve, compatibilidad de versión y opciones específicas del formato elegido: *Schematic (`.schem`)*, *Litematica (`.litematic`)*, *Litematica por partes*, *Piezas Structure Block (`.nbt`, 48³)*, *Mundo jugable Anvil* y *Lista de materiales (CSV / Markdown / JSON)*.
- **Pantalla de Bienvenida y Proyectos Recientes (`#44`):**
  - `pub struct RecentProject { pub path: PathBuf, pub kind_badge: String, pub dims: [u32; 3], pub blocks: u64, pub saved_epoch_secs: u64, pub thumb_png: Option<PathBuf> }` en `Settings` (`max 12`). Al guardar o abrir un proyecto/modelo, se guarda en caché local de usuario una miniatura PNG `256×160` generada en segundo plano.
  - Cuando no hay mundo abierto, el área central muestra el logo, 4 tarjetas de inicio rápido (*Convertir modelo 3D*, *Abrir Schematic*, *Generar terreno*, *Consola Python*) y la cuadrícula de *Proyectos recientes*.
- **Paletas visuales y *Scrubby Sliders* (`#47`):**
  - `PRESETS` en `cantera-core::blocks` expone `representative_blocks(preset: &str) -> &'static [&'static str; 6]`; el selector de paleta muestra las 6 miniaturas 3D de cada preset.
  - `ui_kit::scrubby_slider(ui, pal, label, value, range, quick_chips)`: barra rellena con proporción visual donde arrastrar ajusta suavemente, clic simple habilita entrada por teclado y debajo/al lado ofrece chips rápidos (`32 · 64 · 128 · 256 · 512` en `Lado mayor`).
- **Editores diegéticos (`#48`):**
  - **Carteles WYSIWYG:** lienzo con textura real de tablón del tipo de madera del cartel (del atlas si hay `.jar`, o veta procedural cálida por especie como respaldo), 4 líneas centradas editables directamente sobre la madera con el color RGB real del tinte de Minecraft y halo exterior cuando `glow_text == true` (pestañas Anverso / Reverso).
  - **Cofres y Barriles (`9×3`):** rejilla visual de 27 ranuras estilo inventario con icono/miniatura, badge numérico de cantidad (`1..64`), arrastrar y soltar entre casillas para mover/intercambiar, clic derecho para dividir mitad y buscador inferior con `BlockField`/catálogo de ítems para insertar.

- [ ] **Paso 1: pruebas que fallan**:
  - `recent_projects_dedup_by_path_and_cap_at_12`.
  - `chest_grid_drag_drop_swaps_and_merges_matching_stacks`: mover `32 stone` sobre `16 stone` deja `48 stone`; sobre `oak_log` intercambia ranuras.
  - `every_palette_preset_has_6_valid_representative_blocks`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` y `cargo test -p cantera-core` → fallan.
- [ ] **Paso 3:** implementar `export_hub.rs`, `welcome.rs`, `scrubby_slider`, tarjetas de paletas y `entity_editors.rs`.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): visual export hub, illustrated welcome screen, scrubby sliders and WYSIWYG sign/chest editors`.

---

## Fase 3 — Visor 3D espectacular: Shaders WGSL, Iluminación y Estudio Fotográfico (`#35–#40, #52, #56`)

### Tarea 3.1: Oclusión ambiental (*Ambient Occlusion*) suave por vértice (`#36`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/view/mesher.rs`, `crates/cantera-gui/src/view/render.rs`, `crates/cantera-render/src/{mesh,gpu,raster}.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/view/mesher.rs` y `crates/cantera-render/tests/cpu.rs`

**Interfaces:**
- Función pura `pub fn vertex_ao(side1: bool, side2: bool, corner: bool) -> u8`: fórmula clásica de vóxeles (`if side1 && side2 { 0 } else { 3 - (side1 as u8 + side2 as u8 + corner as u8) }`), mapeada a curva de luminancia `[0.48, 0.68, 0.84, 1.0]`.
- En `mesher.rs`:
  - Precargar al inicio de `mesh_section` una máscara booleana de oclusores completos en pila `ocl: [u32; 18 * 18]` (bitmask en `X` para `18×18×18 = 729 bytes`, consultando las secciones vecinas en bloque una sola vez, no celda por celda).
  - En *greedy meshing*: dos celdas adyacentes solo se fusionan en el mismo quad si además de compartir bloque y forma comparten el mismo cuarteto `[ao0, ao1, ao2, ao3]` (exactamente como hacen los motores de vóxeles con AO para evitar artefactos de interpolación diagonal), y elegir la diagonal de triangulación (`0-1-2 / 0-2-3` vs `0-1-3 / 1-2-3`) que minimiza anisotropía (`ao0 + ao2` vs `ao1 + ao3`).
- Interruptor en menú `Ver` / atmósfera para activar/desactivar AO suave (activo por defecto).

- [ ] **Paso 1: pruebas que fallan** en `view/mesher.rs`:
  - `concave_corner_darkens_inner_vertex_ao`: un rincón de 3 bloques ortogonales da nivel `0` en el vértice interior y `3` en las esquinas exteriores libres.
  - `flat_wall_merges_greedy_quads_with_identical_ao`: una pared plana sin obstáculos conserva fusión greedy en el interior.
  - `diagonal_flip_stays_symmetric_across_axes`: esquinas espejadas eligen diagonales simétricas sin costura oscura.
- [ ] **Paso 2:** `cargo test -p cantera-gui mesher` → falla.
- [ ] **Paso 3:** implementar máscara `18³` rápida, `vertex_ao`, flip de diagonal en `quad_vertices` y soporte equivalente en `cantera-render`.
- [ ] **Paso 4: medición obligatoria:** ejecutar bench/test `blocks_showcase_mesh` y frame time en *DamagedHelmet* 64 → verificar `blocks_showcase_mesh ≤ 1,39 ms` y frame `≤ 3,81 ms`.
- [ ] **Paso 5:** commit `feat(render,gui): fast smooth per-vertex voxel ambient occlusion`.

---

### Tarea 3.2: Bloques emisivos + *Bloom* ligero, Fresnel en agua/cristal y 5 atmósferas de iluminación (`#35`, `#37`, `#38`)

**Archivos:**
- Modificar: `crates/cantera-core/src/blocks.rs`, `crates/cantera-gui/src/view/{mesher,render}.rs`, `crates/cantera-render/src/gpu.rs`, `crates/cantera-gui/src/ui/overlays.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-core/src/blocks.rs` y `crates/cantera-gui/src/view/render.rs`

**Interfaces:**
- En `cantera-core::blocks`: `pub fn block_emission(id: &str) -> u8` (`0..=15`) cubriendo lava, glowstone, shroomlight, sea_lantern, froglight, lantern, soul_lantern, torch, soul_torch, redstone_torch, end_rod, beacon, conduit, crying_obsidian, magma_block, amethyst_cluster, jack_o_lantern, respawn_anchor (`charges>0`), redstone_lamp (`lit=true`), campfire (`lit=true`), candles (`lit=true`), cave_vines (`berries=true`), sculk_catalyst (`bloom=true`) y textos de carteles con `glow_text`.
- Empaquetar `emission (0..15)` y `normal_oct` en `Vertex` para que en `SHADER`:
  - `let effective_shade = mix(in.shade * ao, 1.0, emission);` (los bloques luminosos nunca se ensombrecen por cara inferior ni rincón oscuro).
  - **Pase *Bloom* opcional (`#35`):** renderizar máscara/umbral de píxeles con `emission > 0.4` a una textura a mitad/cuarto de resolución (`Rgba16Float` o `Rgba8Unorm`), aplicar desenfoque gaussiano separable horizontal + vertical de 5 taps y componer aditivamente sobre el visor.
- **Shader translúcido con Fresnel y agua viva (`#37`):**
  - En `translucent_shader`: calcular `view_dir = normalize(u.camera_pos - in.world_pos)`, factor Schlick `fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(N, view_dir), 0.0), 4.0)`, reflejo suave del color cenital de la atmósfera activa, brillo especular solar Blinn-Phong y ondulación sutil opcional de normal en bloques `water` (solo anima si el usuario activa *Agua animada*, respetando *Zero-Idle Repaint* por defecto con ondulación espacial estática).
- **5 Preajustes de Atmósfera (`#38`):**
  - `pub enum AtmospherePreset { CanteraStudio, ClearNoon, GoldenSunset, NightGlow, ClayMaquette }`
  - Controla dirección/color de sol, luz hemisférica cielo/suelo, degradado de fondo, intensidad de *Bloom* (destacado en *Noche*) y en **Modo Maqueta / Arcilla (`ClayMaquette`)** sustituye el albedo de textura en el shader por arcilla mate cálida (`#e8e2d7`) para evaluar volumen y AO puros.
  - Selector rápido compacto en la esquina superior del visor con interpolación suave (`220 ms`) al cambiar de ambiente.

- [ ] **Paso 1: pruebas que fallan**:
  - `emissive_blocks_respect_lit_and_charges_states`: `redstone_lamp[lit=false] → 0`, `redstone_lamp[lit=true] → 15`, `lava → 15`, `stone → 0`.
  - `shaders_compile_and_render_all_five_atmospheres`: test headless `wgpu` (como `crates/cantera-render/tests/gpu.rs`) que compila pipelines opaco, translúcido y *Bloom* y verifica que una linterna en modo `NightGlow` supera en luminancia a una piedra adyacente y que `ClayMaquette` ignora el color de textura conservando el gradiente AO.
- [ ] **Paso 2:** `cargo test -p cantera-core blocks` y `cargo test -p cantera-gui render` → fallan.
- [ ] **Paso 3:** implementar `block_emission`, uniformes de atmósfera/cámara, Fresnel, modo Arcilla y pase *Bloom* a 1/4 de resolución.
- [ ] **Paso 4:** medir frame time con *DamagedHelmet* 64 y *Océano texturizado* 256 → confirmar `≤ 3,81 ms`.
- [ ] **Paso 5:** commit `feat(gui,render): emissive blocks with bloom, water Fresnel and 5 atmosphere presets`.

---

### Tarea 3.3: Contornos 3D con *depth test*, rejilla infinita de suelo con cotas y cortina Antes/Después (`#39`, `#40`, `#52`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/view/render.rs`, `crates/cantera-gui/src/ui/overlays.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/view/render.rs`

**Interfaces:**
- **Pase `wgpu` de cajas y contornos 3D con profundidad (`#39`):**
  - Reemplazar `paint_box_outline` 2D de `egui` por geometría 3D en `SceneResources`:
    1. Pase con `DepthCompare::LessEqual`: caras de selección con velo translúcido al `8 %`, aristas nítidas y **escuadras luminosas (*corner brackets*)** en las 8 esquinas (`length = min(0.35, 0.25 * min_side)`).
    2. Pase con `DepthCompare::Greater`: aristas ocultas detrás de muros renderizadas con patrón discontinuo en espacio de pantalla (`fract(frag_coord.x + frag_coord.y)`) al `25 %` de opacidad.
- **Rejilla infinita de suelo y cotas 3D (`#40`):**
  - Quad en `Y = ground_y` (por defecto `bounds.min.y` o `0.0`) con shader procedural basado en derivadas `fwidth(world.xz)` (antialiasing analítico sin moiré): líneas finas cada `1` bloque, líneas reforzadas cada `16` bloques (fronteras de *chunk*) y *fade-out* radial suave con la distancia a la cámara.
  - Reglas exteriores 3D opcionales en los 3 bordes del `AABB` del modelo con etiquetas flotantes limpias `Ancho (X) × Alto (Y) × Largo (Z)` en bloques.
- **Cortina comparadora «Modelo 3D Original vs. Bloques» (`#52`):**
  - Cuando existe malla original (`.glb/.obj/.stl`), ofrecer en la barra del visor un botón **Comparar** con dos modos:
    - *Opacidad*: deslizador continuo `0 % – 100 %` en `OVERLAY_SHADER` (usando colores de vértice/textura base del modelo cargado cuando estén disponibles).
    - *Cortina dividida*: divisor vertical arrastrable (`split_x ∈ 0.0..=1.0`) en el visor; mediante `pass.set_scissor_rect` en píxeles físicos (`rect * ppp`), la mitad izquierda dibuja el modelo 3D original a opacidad `100 %` y la mitad derecha la construcción en vóxeles con exactamente la misma cámara y profundidad.

- [ ] **Paso 1: pruebas que fallan** en `view/render.rs`:
  - `corner_brackets_generate_24_segments_clamped_to_small_boxes`: una caja `1×1×1` y una `20×10×30` generan escuadras que nunca se cruzan en el centro.
  - `split_scissor_rects_partition_viewport_without_overlap_or_zero_width`: verifica conversión con `pixels_per_point = 1.0`, `1.25` y `1.5` incluso en bordes `split_x = 0.0` y `1.0`.
- [ ] **Paso 2:** `cargo test -p cantera-gui render` → falla.
- [ ] **Paso 3:** implementar el pipeline de cajas 3D con depth test + ocultas punteadas, el shader de rejilla infinita + cotas exteriores y la cortina interactiva Antes/Después.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): depth-tested 3D CAD outlines, infinite chunk grid and before/after split curtain`.

---

### Tarea 3.4: Estudio fotográfico en *Capturar imagen…* con previsualización en vivo y portapapeles (`#56`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/photo_studio.rs`
- Modificar: `crates/cantera-gui/src/panels/render_dialog.rs`, `crates/cantera-render/src/gpu.rs`, `crates/cantera-gui/Cargo.toml` (si hace falta `arboard` para imagen RGBA en portapapeles multiplataforma, o API nativa limpia)
- Pruebas: `#[cfg(test)]` en `ui/photo_studio.rs`

**Interfaces:**
- En `ui/photo_studio.rs`:
  - Miniatura de encuadre en vivo (`320 px` de lado mayor, recalculada en worker con *debounce* de `120 ms` al cambiar cámara, aspecto, atmósfera o rejilla, con guías de encuadre exactas de la proporción elegida).
  - Chips de proporción y resolución rápida: `16:9 (1920×1080)`, `1:1 (1440×1440)`, `9:16 (1080×1920)`, `4K (3840×2160)` y `Libre`.
  - Casilla **Fondo transparente (PNG alfa)** (`background = [0, 0, 0, 0]`, preservando alfa premultiplicado/no-premultiplicado limpio tanto en GPU como CPU).
  - Selector de **Atmósfera / iluminación** independiente o sincronizado con el visor.
  - Botones **Guardar PNG…** y **Copiar al portapapeles** (dispara notificación de confirmación instantánea).

- [ ] **Paso 1: pruebas que fallan**:
  - `aspect_presets_compute_expected_dimensions`: verifica resoluciones de `16:9`, `1:1`, `9:16` y `4K`.
  - `transparent_background_render_keeps_zero_alpha_outside_blocks`: renderizar un cubo sobre `[0,0,0,0]` en GPU y CPU deja `alpha == 0` en las 4 esquinas y `alpha == 255` en el centro.
- [ ] **Paso 2:** `cargo test -p cantera-render` y `cargo test -p cantera-gui photo_studio` → fallan.
- [ ] **Paso 3:** implementar `photo_studio.rs`, asegurar fondo alfa limpio en `cantera-render::gpu` y añadir copia de imagen RGBA al portapapeles.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui,render): live photo studio dialog with aspect presets, alpha PNG and clipboard copy`.

---

## Fase 4 — Dinamismo total e interacción 3D avanzada (`#17–#34, #49–#51, #53–#54, #57`)

### Tarea 4.1: Cámara amortiguada, Vuelo en 1.ª persona (`WASD`), Gizmo 3D cardinal/ortográfico y *Turntable* (`#17`, `#18`, `#19`, `#34`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/view/camera.rs`, `crates/cantera-gui/src/ui/overlays.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/view/camera.rs`

**Interfaces:**
- Evolucionar `view/camera.rs` a `CameraRig`:
  - **Interpolación suave (`#17`):** mantiene pose `current` y pose `goal` (`target`, `yaw`, `pitch`, `distance`, `ortho_blend`). `pub fn step(&mut self, dt: f32) -> bool` aplica decaimiento exponencial independiente de FPS (`alpha = 1.0 - (-dt / 0.055).exp()`, asentamiento completo `~180 ms`), envolviendo `yaw` por el arco más corto (`shortest_angle_delta`) y devolviendo `true` **solo** mientras quede movimiento `> 1e-4` (para pedir `request_repaint()` únicamente en tránsito).
  - **Modo Vuelo Creativo (`#18`):** `pub enum NavMode { Orbit, Fly }`. Se alterna con `V` o temporalmente manteniendo **clic derecho + `W/A/S/D/E/Q`** (`Shift` x3 velocidad, rueda del ratón ajusta `fly_speed` con indicador breve). Al volver a `Orbit`, `target` se reancla suavemente a `eye + forward * distance`.
  - **Perspectiva ↔ Ortográfica y Gizmo 3D (`#19`):**
    - `pub enum ProjectionMode { Perspective, Orthographic }` (`view_proj` y `ray` funcionan exactamente igual en ambos modos para que **todas** las herramientas de raycasting pinten sin error en vista ortográfica de fachada/planta).
    - `GizmoHit`: widget interactivo de `84×84 px` en la esquina superior derecha del visor con ejes `X (E/O)`, `Y (Arriba/Abajo)`, `Z (S/N)` y botón central `Persp / Orto` + esquina `Iso`. Clicar un punto cardinal orienta `goal` a esa cara; arrastrar el gizmo orbita con sensibilidad rápida.
  - **Modo *Turntable* (`#34`):** tecla `T` o botón en modo *Presentación* activa rotación continua suave (`turntable_rps`, ajustable) con opción de desvanecer las tarjetas flotantes hasta mover el ratón.

- [ ] **Paso 1: pruebas que fallan** en `view/camera.rs`:
  - `exponential_smoothing_converges_frame_rate_independently`: avanzar `10 × 0.016 s` vs `160 × 0.001 s` llega al mismo `eye()` (`±1e-2`) y `step` devuelve `false` una vez asentado.
  - `yaw_interpolation_takes_shortest_arc_across_pi`: de `179°` a `-179°` gira `2°`, no `358°`.
  - `orthographic_ray_hits_world_cells_accurately`: `ray(ndc, aspect)` en modo `Orthographic` produce rayos paralelos cuyo origen desplaza en el plano de vista e intersecta la celda esperada.
  - `fly_mode_wasd_moves_eye_along_view_axes`.
- [ ] **Paso 2:** `cargo test -p cantera-gui camera` → falla.
- [ ] **Paso 3:** implementar `CameraRig`, modo `Fly`, proyección ortográfica, el Gizmo 3D interactivo y *Turntable*.
- [ ] **Paso 4:** pruebas y verificación de **0 repaints/s** cuando la cámara termina su transición y *Turntable* está apagado.
- [ ] **Paso 5:** commit `feat(gui): smooth damped camera, WASD fly mode, 3D cardinal/ortho gizmo and turntable`.

---

### Tarea 4.2: Pincel volumétrico 3D (`Alt+Rueda`), trazo continuo, Línea/Bote de pintura 3D, HUD de cursor y cursores dinámicos (`#20`, `#21`, `#22`, `#53`, `#57`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/hud.rs`
- Modificar: `crates/cantera-gui/src/tools.rs`, `crates/cantera-world/src/edit.rs`, `crates/cantera-gui/src/view/render.rs`, `crates/cantera-gui/src/ui/toolbar.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/tools.rs`

**Interfaces:**
- **Pincel volumétrico 3D y radio al vuelo (`#20`):**
  - `Alt + Rueda del ratón` y teclas `[` / `]` ajustan `brush.radius` (`0..=MAX_RADIUS`) mostrando una etiqueta efímera `5×5×5` junto al cursor.
  - Generar malla fantasma translúcida (`alpha = 0.38`) y contorno exterior real de **todas** las celdas de `mirror_cells(&brush_cells(center, brush), mirror_center, symmetry)` (en lugar del cubo `1×1×1` fijo actual).
- **Trazo continuo por arrastre en 1 solo `Undo` (`#21`):**
  - `pub struct StrokeSession` en `tools.rs`: acumula cambios originales `HashMap<IVec3, BlockId>` desde `pointer_down` hasta `pointer_up`, aplicando los bloques en tiempo real al mundo para feedback instantáneo a 60 FPS y emitiendo **un único `WorldEdit` consolidado** al soltar el botón.
  - Mantener `Ctrl` durante el trazo fija el plano del primer impacto (`PlaneLock { origin: IVec3, normal: IVec3 }`) para levantar o pintar paredes y suelos rectos sin escalones accidentales.
- **Línea/Muro elástico y Bote de pintura 3D (`#22`):**
  - `Shift + Clic` en `Place`/`Paint`/`Remove`: traza línea 3D rasterizada (`bresenham_3d(last_cell, target_cell)`) o muro vertical si se mantiene `Shift + Ctrl`, mostrando los bloques fantasma y longitud `L bloques` antes del clic.
  - Nueva variante `Tool::FloodFill` (*Bote de pintura 3D*): `pub fn flood_fill_cells(world: &EditedWorld, start: IVec3, face_plane: Option<u8>, max_cells: usize) -> Vec<IVec3>` reemplaza bloques conectados del mismo `BlockId` (nunca aire) con animación radial breve de destello desde `start`.
- **HUD flotante bajo el cursor (`#53`):**
  - Cápsula discreta en la esquina inferior del visor (`ui/hud.rs`) con miniatura 3D (`28 px`), nombre humano, chips de estado y coordenadas `(X, Y, Z)` del bloque apuntado (fade-out suave cuando el rayo no toca ningún bloque).
- **Cursores contextuales y distintivos de atajos (`#57`):**
  - `ctx.set_cursor_icon(...)`: `Grab`/`Grabbing` al orbitar/panear, `Crosshair` en pinceles/línea, `PointingHand` sobre gizmo/nodos/botones, flechas de redimensión sobre tiradores 3D.
  - Pequeños distintivos (`1`..`8`, `F`) en la esquina inferior derecha de los botones de `tool_rail` (controlados por `settings.toolbar.show_shortcut_badges`).

- [ ] **Paso 1: pruebas que fallan** en `tools.rs`:
  - `stroke_session_consolidates_multi_drag_into_single_undo`: arrastrar por 12 celdas y pulsar `undo()` una sola vez restaura las 12 celdas a su estado previo.
  - `plane_lock_projects_ray_onto_initial_face_plane`.
  - `bresenham_3d_is_6_or_26_connected_without_gaps_and_endpoints_match`.
  - `flood_fill_respects_max_cells_plane_filter_and_ignores_air`.
- [ ] **Paso 2:** `cargo test -p cantera-gui tools` → falla.
- [ ] **Paso 3:** implementar `StrokeSession`, `PlaneLock`, `bresenham_3d`, `Tool::FloodFill`, el fantasma volumétrico del pincel, `ui/hud.rs` y los cursores contextuales.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): volumetric brush preview, single-undo drag strokes, 3D line/flood-fill, cursor HUD and dynamic cursors`.

---

### Tarea 4.3: Fantasmas 3D de Formas/Plantillas, Nodos 3D arrastrables, Manipuladores de Selección y Edición contextual rápida (`#23`, `#24`, `#25`, `#28`)

**Archivos:**
- Modificar: `crates/cantera-gui/src/tools.rs`, `crates/cantera-gui/src/view/{pick,render}.rs`, `crates/cantera-gui/src/panels/{shapes,road,paste}.rs`, `crates/cantera-gui/src/ui/{overlays,dialogs,entity_editors}.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `crates/cantera-gui/src/tools.rs` y `crates/cantera-gui/src/view/pick.rs`

**Interfaces:**
- **Fantasma 3D en vivo (`#23`):**
  - Buffer GPU dedicado `preview_ghost` en `SceneResources` (remallado ligero solo cuando cambia el cursor de celda o un parámetro del diálogo, renderizado con `alpha = 0.50` y pulso sutil):
    - En `Estampar plantilla`: muestra la estructura completa ya rotada/espejada siguiendo al cursor; pulsar **`R`** en el visor la rota `90°` al instante sin abrir ventana.
    - En `Generar forma…`: muestra la forma real voxelizada (esfera, cúpula, cilindro, arco, techo con escaleras, barrido) en vivo mientras se mueven deslizadores.
    - En `Trazar camino`: previsualiza la cinta continua del camino sobre el terreno antes de pulsar `Enter`.
- **Nodos 3D arrastrables para Curvas (*Sweep*) y Caminos (`#24`):**
  - Raycast contra esferas de control (`pick_control_node(ray, nodes, radius) -> Option<usize>`) dibujadas en 3D con etiqueta numerada `1 → 2 → 3`.
  - Arrastrar un nodo mueve su posición sobre el terreno (o en eje vertical manteniendo `Alt`), clic en el punto medio `+` de un segmento inserta un nodo intermedio y clic derecho sobre un nodo lo elimina, actualizando el fantasma 3D en directo.
- **Selección elástica y manipuladores 3D (`#25`):**
  - Tras el primer clic de `Select`, la caja sigue elásticamente al cursor mostrando medidas `X × Y × Z (N celdas)` en vivo antes del segundo clic.
  - Con selección activa, 6 tiradores en el centro de cada cara (`±X, ±Y, ±Z`) permiten estirar/encoger la caja arrastrando en 3D (`pick_box_handle`).
  - Modo **Transformar contenido seleccionado**: flechas de eje para mover la estructura seleccionada, botones/atajos para rotar `90°` o espejar in-situ, y `Alt + Arrastrar` para clonar la selección dejando el original intacto.
- **Edición directa contextual sobre bloques (`#28`):**
  - Pulsar **`R`** apuntando a un bloque del mundo (cuando no se está estampando plantilla) cicla inteligentemente su propiedad de orientación (`facing`: `N→E→S→O`, `axis`: `Y→X→Z`, o `Shift+R` para `half`: `bottom↔top`) en un paso de `Undo`.
  - **`Alt + Clic`** o **doble clic** sobre un cartel, cofre, barril o estandarte abre una tarjeta popover flotante anclada a la proyección 2D del bloque con su editor diegético (`entity_editors.rs`) sin pasar por menús ni cambiar a `Select`.

- [ ] **Paso 1: pruebas que fallan**:
  - `cycle_block_orientation_rotates_facing_axis_and_half`: prueba `oak_stairs[facing=north,half=bottom]`, `oak_log[axis=y]` y bloques sin propiedades (no hace nada).
  - `pick_box_handle_selects_frontmost_face_and_resizes_axis_cleanly`: estirar `+X` más allá de `-X` invierte `min/max` manteniendo un `IBox` válido.
  - `control_node_insert_drag_and_delete_preserve_curve_order`.
  - `selection_clone_and_rotate_90_preserve_blocks_and_entities`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` → fallan.
- [ ] **Paso 3:** implementar `preview_ghost`, nodos 3D interactivos, caja elástica + 6 tiradores + transformación/clonado de selección, rotación rápida con `R` y popovers diegéticos con `Alt+Clic` / doble clic.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): live 3D ghosts, draggable curve nodes, 3D selection gizmos and quick R/popover block editing`.

---

### Tarea 4.4: *Live Hover Link* con Rayos X, Mapa de alturas vivo en Terreno, Corte `Y` en vivo y *Blueprint* 2D (`#26`, `#29`, `#30`, `#31`)

**Archivos:**
- Crear: `crates/cantera-gui/src/ui/terrain_map.rs`, `crates/cantera-gui/src/ui/blueprint.rs`
- Modificar: `crates/cantera-gui/src/view/render.rs`, `crates/cantera-render/src/slice.rs`, `crates/cantera-gui/src/ui/{materials,bottom_panel,overlays,dialogs}.rs`
- Pruebas: `#[cfg(test)]` en `ui/terrain_map.rs` y `ui/blueprint.rs`

**Interfaces:**
- ***Live Hover Link* y Modo Aislar / Rayos X (`#26`):**
  - Pasar el cursor sobre una fila de *Materiales* asigna `hover_highlight_block` al instante sin clicar; pasar sobre un elemento de *Diagnóstico* dibuja un aro 3D pulsante en su coordenada.
  - Activar el ojo *Aislar* en un material (o mantener `Alt` al pasar sobre la fila) activa `xray_solo_block` en los uniformes del shader: los bloques distintos de `xray_solo_block` se descartan del pase opaco o pasan a una silueta fantasma translúcida al `12 %` de opacidad sin escritura de profundidad bloqueante, revelando bloques ocultos/enterrados a 60+ FPS.
- **Mapa topográfico interactivo en *Terreno…* y *Clima…* (`#29`):**
  - En `ui/terrain_map.rs`: rasterizador rápido en CPU (`160×160 px`, `< 1.5 ms` con `rayon` o bucle directo usando la misma función de ruido de `cantera-world`) con paleta hipsométrica (agua profunda, costa, pradera, roca, nieve) y curvas de nivel cada 8 bloques.
  - Arrastrar el lienzo desplaza `(offset_x, offset_z)`, rueda ajusta escala, botón `🎲` genera semilla aleatoria y casilla *Vista previa 3D en vivo* actualiza el terreno con *debounce* ligero.
- **Plano de corte `Y` en vivo y Guía de construcción capa a capa (`#30`):**
  - Control deslizante vertical de doble cabezal (`y_min..=y_max`) al borde derecho del visor enviado por uniforme al shader (`if world_pos.y < u.cut_y_min || world_pos.y > u.cut_y_max { discard; }` — cero remallado, 60+ FPS).
  - **Modo Guía de Construcción:** fija el tope en la capa `Y` activa (`100 %` de brillo), atenúa las capas `< Y` al `45 %` como referencia estructural, habilita `RePág` / `AvPág` (`▲ Subir capa` / `▼ Bajar capa`) y muestra una tarjeta flotante con la lista exacta de materiales de **ese piso `Y`**.
- **Visor 2D interactivo tipo *Blueprint* (`#31`):**
  - En `ui/blueprint.rs` (pestaña *Inspección → Plano de corte*): renderiza la capa `Y` a todo color con las texturas reales de cara superior del atlas (o `slice_image` mejorado con texturas), zoom continuo (`1 px` a `48 px` por bloque), paneo con arrastre, rejilla de chunks `16×16`, tooltip de coordenadas/bloque bajo el ratón, **clic para enfocar la cámara 3D** suavemente en esa celda, y botón *Copiar ASCII* conservado para agentes.

- [ ] **Paso 1: pruebas que fallan**:
  - `terrain_preview_image_matches_world_height_function_and_water_level`: el color de agua aparece exactamente donde `height < water_level`.
  - `layer_material_counts_match_single_y_slice`: el conteo del piso `Y` en el Modo Guía coincide con iterar `x, z` a altura fija `Y`.
  - `blueprint_screen_to_cell_roundtrips_under_pan_and_zoom`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` → fallan.
- [ ] **Paso 3:** implementar uniformes `xray_solo_block` y `cut_y_min/max` + atenuación de Guía en `view/render.rs`, `terrain_map.rs` y `blueprint.rs`.
- [ ] **Paso 4:** pruebas y clippy en verde.
- [ ] **Paso 5:** commit `feat(gui): GPU X-ray material solo, live terrain heightmap, 3D Y-cutaway builder guide and 2D blueprint viewer`.

---

### Tarea 4.5: *Pie Menu* (`Q`), Paleta `Ctrl+K`, *Toasts* accionables, *Drag & Drop* inteligente, Historial interactivo, Coreografía IA y Micro-animaciones (`#27`, `#32`, `#33`, `#49`–`#51`, `#54`)

**Archivos:**
- Crear: `crates/cantera-gui/src/command_palette.rs`, `crates/cantera-gui/src/toasts.rs`, `crates/cantera-gui/src/ui/pie_menu.rs`, `crates/cantera-gui/src/ui/undo_strip.rs`
- Modificar: `crates/cantera-world/src/edit.rs`, `crates/cantera-gui/src/view/render.rs`, `crates/cantera-gui/src/ui/{top_bar,overlays,materials,bottom_panel}.rs`, `crates/cantera-gui/src/app.rs`
- Pruebas: `#[cfg(test)]` en `command_palette.rs`, `toasts.rs`, `ui/pie_menu.rs` y `ui/undo_strip.rs`

**Interfaces:**
- **Micro-animaciones fluidas (`#49`):** helpers en `ui_kit.rs` basados en `ctx.animate_value_with_time` (`120–180 ms`) para indicador deslizante de pestaña activa, barras de porcentaje en *Materiales*, elevación sutil en hover de tarjetas y pulso suave de progreso cuando hay un job en segundo plano (deteniéndose al terminar el job).
- **Sistema de *Toasts* apilables (`#50`):**
  - `pub struct ToastQueue` en `toasts.rs`: severidad (`Info`, `Success`, `Warning`, `Error`), TTL (`4.0 s` por defecto, pausado mientras `hovered == true`), máximo 4 visibles con deslizamiento de entrada y acción opcional (`ToastAction::OpenFile(PathBuf)`, `RevealInFolder(PathBuf)`, `UndoLastEdit`). Sustituye los avisos grises perdidos y los banners bloqueantes no críticos.
- ***Drag & Drop* reactivo a pantalla completa (`#51`):**
  - Al detectar `ctx.input(|i| !i.raw.hovered_files.is_empty())`, dibuja un overlay translúcido con marco punteado animado e icono según extensión (`.glb`, `.schem`, `.py`, `.cantera`). Si ya hay un mundo abierto y el archivo es `.schem`/`.litematic`, divide el visor en dos zonas claras: **Izquierda — Abrir como proyecto nuevo** y **Derecha — Cargar como plantilla para estampar**.
- **Paleta de comandos universal `Ctrl+K` (`#54`):**
  - `command_palette.rs` (sin `egui`): indexa todas las herramientas, diálogos, comandos de exportación, cambio de tema/acento/escala/workspace, bloques del catálogo activo y sintaxis rápida `goto x y z` (p. ej. `12 64 -30` enfoca la cámara en esa celda) con *fuzzy matching* puntuado por fronteras de palabra y prefijos.
- **Menú radial *Pie Menu* con `Q` (`#27`):**
  - En `ui/pie_menu.rs`: mantener pulsada `Q` despliega bajo el cursor un anillo interior de 8 sectores (las 8 herramientas) y un anillo exterior con los 6 últimos bloques usados + *Encuadrar (`F`)* / *Rellenar selección*; `pie_sector(center, cursor, deadzone) -> Option<PieChoice>` selecciona al soltar `Q` (o al hacer clic).
- **Tira visual del Historial — *Undo Timeline* (`#33`):**
  - Enriquecer cada paso de `EditedWorld` con resumen (`op_kind`, `primary_block: Option<BlockId>`, `cell_count: usize`).
  - Clicar `▾` junto a `Deshacer` en la barra superior despliega la lista cronológica con icono, descripción legible (*«Pintar Ladrillos de piedra (34)»*, *«Generar cúpula (180)»*) y salto directo `undo_to(step_index)` / `redo_to(step_index)` en un clic, resaltando en hover los pasos que se revertirían.
- **Coreografía visual en vivo para Scripts Python y Puente IA MCP (`#32`):**
  - Cuando `poll_live` o `poll_script` actualiza secciones `Vec<IVec3>`, registra `section_flash: HashMap<IVec3, Instant>` (`TTL = 300 ms`) enviado por sección a `SceneResources` para aplicar un destello cálido decreciente sobre los bloques recién nacidos/modificados.
  - Muestra píldora flotante viva *"Agente construyendo · +N bloques"* con interruptor **Seguir actividad con la cámara** (interpola `CameraRig` hacia el centroide de las secciones tocadas) y opción para resaltar con contorno sutil las *ediciones manuales del usuario* sobre el mundo base del script.

- [ ] **Paso 1: pruebas que fallan**:
  - `fuzzy_command_palette_ranks_actions_blocks_and_parses_coordinates`: `"clm"` encuentra *Clima y desgaste…*, `"45 70 -12"` ofrece acción `Saltar a (45, 70, -12)`.
  - `toast_queue_expires_after_ttl_unless_hovered_and_caps_visible_stack`.
  - `pie_sector_respects_center_deadzone_and_maps_8_angles_accurately`.
  - `undo_timeline_jumps_multiple_steps_forward_and_backward_losslessly`.
  - `drop_zone_splits_only_when_world_is_open_and_file_is_schematic`.
- [ ] **Paso 2:** `cargo test -p cantera-gui` y `cargo test -p cantera-world` → fallan.
- [ ] **Paso 3:** implementar `command_palette.rs`, `toasts.rs`, `pie_menu.rs`, `undo_strip.rs`, el overlay de *Drag & Drop*, las micro-animaciones y la coreografía de destello por sección para Python/MCP.
- [ ] **Paso 4:** pruebas, clippy y comprobación de **0 repaints/s** una vez extinguido el destello de `300 ms` y cerrados los *toasts*.
- [ ] **Paso 5:** commit `feat(gui): Ctrl+K command palette, Q pie menu, actionable toasts, undo timeline, smart drop zones and live AI choreography`.

---

## Protocolo de verificación y cierre final

Al concluir las 4 fases, ejecutar una pasada integral de validación y medición antes de dar por cerrado el plan:

- [ ] **Calidad y pruebas estáticas:**
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings`
  - `cargo test --workspace --offline -j 2`
  - Con jar local disponible: `$env:CANTERA_TEST_JAR="local/26.2.jar"; cargo test --workspace --offline -j 2 -- --include-ignored`
  - Extensión Python y MCP intactos: `$env:VIRTUAL_ENV=".venv"; .venv/Scripts/maturin develop --release -m crates/cantera-py/Cargo.toml; .venv/Scripts/pytest crates/cantera-py/tests`
- [ ] **Batería de rendimiento frente a `docs/proximos-pasos/estado-actual.md`:**
  - Compilar `cargo build --release -p cantera-gui`.
  - Medir con `$env:CANTERA_FPS=1` sobre `local/real/DamagedHelmet.glb` (tamaño 64):
    - Visor orbitando con AO activo: **≤ 3,81 ms/frame**.
    - Catálogo único de bloques abierto y filtrando en vivo: **≤ 16 ms/frame** de pico; al cerrarlo recupera la media previa.
    - Escena en reposo sin interacción ni *Turntable*: **0 repaints continuos** en el contador de frames de `egui`.
  - Medir recarga de scripts: `$env:CANTERA_TEST_PYTHON=".venv/Scripts/python.exe"; cargo test --release -p cantera-gui --test worker -- --include-ignored --nocapture measure_reload_latency` dentro de `±5 %` de la línea base.
- [ ] **Revisión visual cruzada:**
  - Probar escalas `80 %`, `100 %` y `150 %` en ventana compacta (`960×640`) y amplia (`1920×1080`), en Español e Inglés, alternando los 5 temas, Modo Zen (`Tab`), corte `Y` en vivo, Rayos X en Materiales y cortina Antes/Después.
  - Actualizar `docs/diseno-ui.md` y `docs/proximos-pasos/estado-actual.md` con las nuevas capacidades y mediciones finales.

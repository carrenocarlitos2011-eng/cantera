# cantera-gui — rediseño de la interfaz

Fecha: 2026-12-13. Estado: aprobado en chat, pendiente de revisión escrita.

## Objetivo

Rediseñar la UI de `cantera-gui` (egui 0.38 + wgpu) con la identidad del logo
(`cantera-art/`): fondos oscuros cálidos, crema `#eae5dc` y naranja `#d97742`,
sin perder rendimiento. Hoy la app usa el tema por defecto de egui sin ningún
estilo propio.

**Éxito:** la app se ve coherente con la marca en modo oscuro y claro, todas
las funciones actuales siguen accesibles (nada se pierde) y el tiempo de frame
con un modelo grande no empeora.

## Decisiones de Ian

| Tema | Decisión |
|---|---|
| Alcance | Rediseño completo (tema + layout) |
| Fondo del viewport | Degradado oscuro sutil |
| Logo | Icono de ventana, barra de menú, pantalla vacía, ventana de bienvenida |
| Fuente | Incluir Inter |
| Toolbar de edición | Vertical flotante a la izquierda del viewport |
| Iconos | Fuente de iconos Phosphor |
| Paneles laterales | Secciones colapsables |
| Modos | Oscuro + claro (selector en Settings) |
| Opciones de herramienta | Píldora flotante contextual arriba del viewport |
| Exportar | Botón naranja arriba a la derecha |
| Colores 3D | Hover crema, selección y resaltado naranja |
| Rendimiento | Medir tiempo de frame antes y después |
| Tono oscuro | Carbón cálido |
| Esquinas | Redondeo de 6px |

## Arquitectura

Dos módulos nuevos en `crates/cantera-gui/src/`. `app.rs` los usa y no crece
en lógica de estilo.

### `theme.rs`

- `ThemeMode { Dark, Light }` (serde, `Default = Dark`), guardado en
  `Settings` junto a `locale`. Un campo ausente en un archivo de settings
  antiguo carga `Dark`.
- `Palette` (struct de `Color32`):
  `bg, panel, widget, widget_hover, border, text, text_weak, accent,
  accent_hover, accent_text, viewport_top, viewport_bottom, hover_outline,
  selection, danger, warning`.
- `Palette::dark()`:
  - fondos: bg `#16130f`, panel `#1e1a16`, widget `#2a251f`, border `#3a332b`;
  - texto: text `#eae5dc`, text_weak `#9c948a`;
  - acento: accent `#d97742`, accent_hover `#e8895a`;
  - viewport: `#2a241e → #121010`;
  - contornos: hover crema `#eae5dc`, selección naranja.
- `Palette::light()`:
  - fondos: bg `#eae5dc`, panel `#f3efe8`, widget `#e2dcd2`, border `#cfc6b8`;
  - texto: text `#1e1a16`, text_weak `#6b6259`;
  - acento: el mismo naranja;
  - viewport: `#f3efe8 → #d9d1c4`;
  - contornos: hover carbón `#1e1a16`, selección naranja.
- `apply(ctx, mode)`:
  - Construye las `Visuals` y el `Style` (esquinas de 6px, espaciado
    `item_spacing 8×6`, `button_padding 10×5`, `selection.bg_fill = accent`,
    estados hover/active con el acento).
  - **Solo se llama al arrancar y cuando cambia el modo**, nunca en cada frame.
- `install_fonts(ctx)`:
  - Inter Regular como proporcional y Inter SemiBold como familia
    `Name("semibold")`.
  - Phosphor Regular como fallback de la familia proporcional.
  - Todo con `include_bytes!` desde `crates/cantera-gui/assets/fonts/`.
- `TextStyle`: Heading 15 SemiBold, Body 13.5, Button 13.5, Small 11.5,
  Monospace 12.5.
- `window_icon() -> egui::IconData`: icono de 256×256 RGBA generado al
  arrancar, rasterizando los polígonos del logo (los mismos que usa
  `paint_logo`) con una prueba punto-en-polígono y supermuestreo 4×4 para
  suavizar los bordes.
  - Fondo transparente, la "C" en crema y los bloques en naranja.
  - No hacen falta dependencias nuevas ni decodificar un PNG (hoy `image`
    solo es dev-dependency).
  - Coste: unos pocos ms una sola vez al arrancar.

### `ui_kit.rs`

Widgets reutilizables, todos sin estado propio:

- `section(ui, id, title, default_open, body)`: encabezado colapsable
  (`CollapsingHeader` con título SemiBold y texto tenue).
- `floating(ui_ctx, id, anchor, offset, body)`: `egui::Area` con un `Frame`
  redondeado (panel, borde y sombra suave) para la toolbar y la píldora.
- `primary_button(ui, icon, text) -> Response`: botón relleno de naranja con
  texto `accent_text`.
- `icon_button(ui, icon, selected, tooltip) -> Response`: botón cuadrado de
  32 px. Seleccionado = fondo naranja.
- `chip(ui, text, color)`: etiqueta pequeña con fondo redondeado.
- `paint_logo(painter, rect, palette)`: dibuja los 8 polígonos del
  `logo.svg` (viewBox `298 242 675 739`) escalados a `rect`.
  - La forma "C" va en `text` y los bloques en `accent`.
  - Se usa `convex_polygon` cuando la pieza es convexa; las dos piezas no
    convexas (cara superior y cara "C") se dibujan como malla triangulada
    fija precalculada.
- `viewport_gradient(painter, rect, top, bottom)`: una malla de 4 vértices
  con colores por vértice.

### Iconos

Hay que comprobar si `egui-phosphor 0.15` compila con egui 0.38.
- Si compila: se usa la dependencia.
- Si no: se versiona `Phosphor.ttf` (MIT) en assets con un módulo `icons`
  que define como `&str` solo los glifos que usamos (unos 25).

## Layout

- **Barra superior** (`Panel::top`):
  - logo de 18 px + "cantera" en SemiBold;
  - menús File / Edit / View con icono en cada entrada;
  - a la derecha, `primary_button("Export…")`. Aparece deshabilitado si no
    hay mundo o si ya se está exportando (la misma condición de hoy).
- **Panel izquierdo** "Conversion": el contenido de `conversion_panel` se
  reparte en secciones colapsables sin cambiar la lógica:
  - Model (archivo actual)
  - Size (modo + valor)
  - Orientation (up axis)
  - Fill / interior
  - Palette / blocks
  - Version
  - el resto de controles actuales, en la sección que les corresponda
    según su significado.
- **Panel derecho** "Materials":
  - buscador con icono;
  - tarjeta del material seleccionado con Replace / Exclude / Highlight;
  - filas de 24 px con muestra de 20 px y contador en texto tenue;
  - selección en naranja;
  - "Copy list" como botón de icono.
- **Viewport** (`CentralPanel` sin márgenes):
  1. Degradado de fondo pintado antes del callback de wgpu.
  2. Callback de la escena (sin cambios).
  3. Toolbar vertical flotante, anclada arriba a la izquierda con margen de
     12 px:
     - un `icon_button` por herramienta de `Tool::ALL`, con tooltip
       "Label · Shortcut: N";
     - un separador;
     - el chip del bloque activo (muestra + nombre corto), que abre el
       picker igual que hoy.
  4. Píldora contextual centrada arriba: `brush_row` y/o `selection_row`
     dentro de `floating`. Solo aparece cuando hoy aparecerían esas filas.
  5. Banners (error y vista limitada) como tarjetas flotantes abajo al centro:
     el error en `danger` con "Dismiss" y la vista limitada en `warning`.
  6. Contornos de hover y selección con los colores de la paleta.
- **Pantalla vacía** (sin mundo):
  - el degradado;
  - logo de 120 px centrado;
  - título "Drop a model or script here";
  - formatos en texto tenue;
  - `primary_button("Open…")`, que llama a `pick_model`.
- **Barra de estado** compacta:
  - tamaño y número de bloques;
  - barra de progreso con relleno naranja;
  - chip de avisos;
  - enlace "Flat colors · Configure textures…".
  - Ya no lleva el botón Exportar.
- **Ventanas** (Settings, first-run, confirm, quit, warnings, replace,
  picker):
  - heredan el estilo;
  - first-run añade el logo de 64 px arriba;
  - Settings añade una sección "Appearance" con el selector Dark/Light,
    junto al de idioma.
- **Panel de scripts**: mismo contenido. Los colores de aviso y error salen
  de `palette.warning` y `palette.danger`.

## Render

- `render.rs`: la constante de resaltado del WGSL pasa de
  `vec3(1.0, 0.85, 0.1)` al naranja de la marca en sRGB normalizado `(0.851, 0.467, 0.259)`, el mismo espacio que la constante actual. No hay ningún otro
  cambio en el pipeline.
- `HOVER_COLOR` y `SELECTION_COLOR` dejan de ser constantes y se leen de la
  paleta activa.

## i18n

Los textos nuevos van en `Strings` (EN y ES):
- `appearance`, `theme_dark`, `theme_light`
- `drop_here`, `formats_hint`
- `section_*` (un string por sección)

Los textos existentes que hoy están fijos en `app.rs` y se tocan en este
rediseño también pasan a `Strings`. Los que no se tocan se quedan como están
(fuera de alcance).

## Rendimiento

- El estilo, las fuentes y el icono se configuran una sola vez.
- Por frame solo se suman:
  - una malla de 4 vértices (degradado);
  - unos 8 polígonos del logo, y solo en las pantallas donde aparece;
  - 2 `Area` flotantes.
- Medición:
  - con un overlay que solo se activa con la variable de entorno
    `CANTERA_FPS=1` (en cualquier build) y muestra el tiempo de frame promedio de los últimos
    120 frames;
  - se mide en build release con un modelo grande, antes del primer commit
    del rediseño y al final;
  - criterio: la diferencia está dentro del ruido (±5 %).

## Pruebas

- `theme`:
  - el contraste entre text/bg y text/panel es ≥ 4.5:1 en ambas paletas;
  - accent_text sobre accent es ≥ 4.5:1;
  - text_weak sobre panel es ≥ 3:1.
- `theme`: `ThemeMode` hace roundtrip serde y un JSON de settings sin el
  campo carga `Dark`.
- `ui_kit`:
  - los polígonos del logo escalados a un rect caen dentro del rect;
  - la triangulación precalculada cubre el área del polígono original (suma
    de áreas igual, con tolerancia).
- Los tests existentes de `cantera-gui` siguen en verde.
- Verificación final:
  - `cargo test --workspace`;
  - `cargo clippy -D warnings`;
  - `cargo fmt`;
  - capturas de la app (vacía, con modelo, ambos modos).
- Commit en `main` después de cada paso.

## Fuera de alcance

- Cambios de lógica de conversión, edición o exportación.
- Traducir todos los textos existentes de `app.rs`.
- Cambios en el shader más allá de la constante de resaltado.
- Animaciones de UI.

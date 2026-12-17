# Diseño de la interfaz de cantera-gui

Guía de la identidad visual de la app de escritorio (egui 0.38 + wgpu): la
paleta, la tipografía, los componentes, el layout y las reglas que hay que
respetar al añadir UI nueva. La decisión original y sus motivos están en
`docs/superpowers/specs/2026-12-13-gui-redesign-design.md`; esta guía describe
cómo quedó en la versión 1.0.0.

El código vive en dos módulos:

- `crates/cantera-gui/src/theme.rs`: paletas, fuentes y estilo de egui.
- `crates/cantera-gui/src/ui_kit.rs`: widgets reutilizables sin estado.

## Marca

El logo (`cantera-art/logo.svg`) es una "C" isométrica hecha de bloques con
cinco bloques sueltos. Tiene dos colores:

| Parte | Color |
|---|---|
| La "C" | crema `#eae5dc` (en la UI oscura) o carbón (en la clara) |
| Los bloques sueltos | naranja `#d97742` |

Los polígonos del logo están en `logo.rs` y se usan para todo: la barra
superior (18 px), la pantalla vacía (120 px), la ventana de bienvenida (64 px)
y el icono de la ventana. Se dibujan como mallas trianguladas una sola vez,
sin imágenes.

### Icono de los programas

El icono es el logo en **negro `#16130f` con bloques naranjas** sobre fondo
transparente.

- La ventana lo genera al arrancar con `logo::rasterize` (256 px,
  antialias 4×4), en `main.rs`.
- `cantera.exe`, `cantera-gui.exe` y el instalador de Windows llevan
  `crates/cantera-gui/assets/cantera.ico` (16, 24, 32, 48, 64, 128 y 256 px).
  Lo incrustan los `build.rs` de `cantera-gui` y `cantera-cli` con
  `winresource`, solo en Windows; el instalador lo toma de `SetupIconFile`.
- Si cambia el logo o sus colores, hay que regenerar el `.ico` con
  `logo::rasterize` en esos tamaños para que coincida con el de la ventana.

## Paleta

Hay dos modos, **oscuro** (por defecto) y **claro**, elegibles en
Settings → Appearance y guardados con el resto de la configuración. Los dos
comparten el naranja; cambian los fondos y el texto. Los tonos oscuros son
"carbón cálido": marrones casi negros, nunca gris neutro.

| Rol | Uso | Oscuro | Claro |
|---|---|---|---|
| `bg` | fondo más profundo, campos de texto | `#16130f` | `#eae5dc` |
| `panel` | paneles, ventanas, tarjetas flotantes | `#1e1a16` | `#f3efe8` |
| `widget` | botones y controles en reposo | `#2a251f` | `#e2dcd2` |
| `widget_hover` | controles bajo el puntero | `#342e27` | `#d8d0c4` |
| `border` | bordes de paneles y controles | `#3a332b` | `#cfc6b8` |
| `text` | texto principal | `#eae5dc` | `#1e1a16` |
| `text_weak` | texto secundario, contadores, pistas | `#9c948a` | `#6b6259` |
| `accent` | acción principal, selección, herramienta activa | `#d97742` | `#d97742` |
| `accent_hover` | acento bajo el puntero | `#e8895a` | `#c4662f` |
| `accent_text` | texto sobre fondo naranja | `#16130f` | `#16130f` |
| `viewport_top` | degradado del visor, arriba | `#2a241e` | `#f3efe8` |
| `viewport_bottom` | degradado del visor, abajo | `#121010` | `#d9d1c4` |
| `hover_outline` | contorno del bloque bajo el puntero | `#eae5dc` | `#1e1a16` |
| `selection` | contorno de la selección | `#d97742` | `#d97742` |
| `danger` | errores, banner de error | `#c4553f` | `#b3412c` |
| `warning` | avisos, vista limitada | `#d9a441` | `#a8731a` |

En la escena 3D, el resaltado de un material mezcla el color del bloque al
50 % con el naranja de la marca (`vec3(0.851, 0.467, 0.259)` en
`view/render.rs`).

### Contraste

El test `theme::tests::palettes_meet_contrast` comprueba en los dos modos,
con la fórmula WCAG:

- `text` sobre `bg` y sobre `panel`: al menos 4.5:1;
- `accent_text` sobre `accent`: al menos 4.5:1 (por eso el texto de los
  botones naranjas es carbón, no blanco);
- `text_weak` sobre `panel`: al menos 3:1.

Cualquier color nuevo o cambiado tiene que seguir pasando ese test.

### Reglas de color

- **Un solo botón naranja por pantalla**: la acción principal (Export en la
  barra superior, Open en la pantalla vacía, Use selected en la bienvenida).
  Usa `ui_kit::primary_button`; no pintes otros botones de naranja.
- El naranja también marca estado activo: herramienta elegida, fila
  seleccionada, controles pulsados, selección en el visor.
- Rojo (`danger`) y amarillo (`warning`) solo para errores y avisos.
- Nunca escribas un color a mano en `app.rs`: léelo de `self.pal()`.

## Tipografía

- **Inter** Regular para todo el texto e Inter SemiBold para títulos de
  sección y para el estilo Heading (títulos de panel y de ventana, familia
  `SEMIBOLD`). Van incrustadas desde `assets/fonts/`.
- **Phosphor** (Regular) para los iconos, en la familia `ICONS`, que pone
  Phosphor antes que Inter. Hace falta porque Inter tiene glifos propios en
  el área de uso privado que tapan los de Phosphor (por ejemplo, la flecha de
  órbita salía como un punto). Escribe los iconos con `ui_kit::icon(glyph)`,
  nunca pegando el glifo dentro de un texto normal.

| Estilo | Tamaño |
|---|---|
| Heading | 16 (SemiBold) |
| Body | 13.5 |
| Button | 13.5 |
| Small | 11.5 |
| Monospace | 12.5 |

## Forma y espaciado

| Elemento | Valor |
|---|---|
| Esquinas de controles y menús | 6 px |
| Esquinas de ventanas y tarjetas flotantes | 8 px |
| Esquinas de chips | 10 px |
| `item_spacing` | 8 × 6 |
| `button_padding` | 10 × 5 |
| Botón de icono | 32 × 32 px |
| Fila de Materials | 30 px de alto, muestra de 20 px con borde |
| Margen de los paneles laterales | 12 × 10 (ancho mínimo 210) |
| Sombra de tarjetas flotantes | desplazada 2 px, desenfoque 8, negro al 24 % |

## Componentes (`ui_kit.rs`)

| Función | Qué es |
|---|---|
| `section` | Sección colapsable con título SemiBold |
| `floating` | Tarjeta flotante sobre el visor; nunca sale de los límites que recibe |
| `primary_button` | El botón naranja de la acción principal, con icono opcional |
| `icon_button` | Botón cuadrado de 32 px con tooltip; naranja si está activo |
| `chip` | Etiqueta pequeña redondeada (p. ej. el contador de avisos) |
| `icon` | Texto con un glifo de Phosphor en la familia correcta |
| `paint_logo` / `logo_mesh` | El logo escalado a un rectángulo |
| `gradient_mesh` | Degradado vertical de dos colores en una malla de 4 vértices |

## Layout

- **Barra superior:** logo y nombre, menús File / Edit / View con iconos y, a
  la derecha, el botón naranja **Export**.
- **Panel izquierdo, Conversion:** secciones colapsables Model, Size &
  orientation, Fill, Blocks y Minecraft version.
- **Panel derecho, Materials:** botón de copiar, buscador con icono, tarjeta
  del material seleccionado y la lista. Cada fila, entera clicable, es
  muestra + nombre + contador a la derecha, con una barra fina (riel tenue y
  relleno naranja) que mide cuánto se usa el bloque frente al más usado. Los
  nombres largos se cortan con "…" y el id completo sale al pasar el puntero.
  Las filas tienen altura fija, así que la lista usa `show_rows` y solo
  dibuja las visibles, por larga que sea la paleta.
- **Visor:** degradado de fondo y, encima, tarjetas flotantes:
  - la barra de herramientas vertical arriba a la izquierda (Orbit, Place,
    Remove, Paint, Eyedropper, Select y la muestra del bloque activo);
  - la píldora de opciones arriba al centro, solo cuando la herramienta la
    usa. Las opciones del pincel y las de la selección van en bloques uno
    debajo del otro, nunca en el mismo renglón;
  - los banners de error y de vista limitada abajo al centro.
- **Pantalla vacía:** logo de 120 px, "Drop a model or script here", los
  formatos aceptados y el botón naranja **Open**.
- **Barra de estado:** tamaño y bloques, progreso con relleno naranja, chip de
  avisos y el enlace de texturas.

### Reglas de las tarjetas flotantes

- Viven en `Order::Middle`: una ventana abierta después queda encima.
- Los clics sobre ellas nunca llegan al modelo (`viewport_accepts_pointer`).
- `floating` coloca la tarjeta con el tamaño del frame anterior y la mantiene
  dentro de sus límites. Si no cabe, empieza en el borde izquierdo de los
  límites; no se centra desbordándose (el `constrain` de egui sí lo haría).
- La píldora usa `pill_span`: el visor a la derecha de la barra de
  herramientas, con 12 px de margen. Así nunca tapa las herramientas, por
  ancha que sea o por angosta que esté la ventana.

## Rendimiento

El estilo, las fuentes y el icono se configuran una sola vez (al arrancar y al
cambiar de modo). Por frame solo se añaden una malla de 4 vértices, el logo
donde aparece y las tarjetas flotantes.

Con `CANTERA_FPS=1` se desactiva el vsync y se imprime el tiempo de frame.
Medido en release con DamagedHelmet a tamaño 64 en una GPU integrada: 3.6 ms
con la UI nueva contra 4.06 ms antes del rediseño.

## Novedades de la UI (Fases 0–4, v1.1.0)

- **Sistema visual y micro-animaciones (`ui_kit.rs`):** tokens tipográficos (`text_secondary`, `text_mono`, `text_heading`), `animate_tab_x`, `animate_fraction`, `animate_hover_lift` y `job_pulse` para indicadores activos sin repintados continuos en reposo.
- **Paneles y herramientas nuevas:**
  - `ui/top_bar.rs`: tira desplegable de historial (`UndoStrip`), botón de paleta de comandos (`Ctrl+K`) y pulso de actividad.
  - `ui/materials.rs`: buscador de materiales, agrupación por familia, barra porcentual animada, formato en bloques/stacks/shulkers y **X-ray solo bloque** en GPU (`xray_solo_block`).
  - `ui/photo_studio.rs`: estudio de captura con vista previa en vivo (320 px), presets de relación de aspecto, transparencia alfa en GPU/CPU y copia directa al portapapeles (`arboard`).
  - `ui/terrain_map.rs` y `ui/blueprint.rs`: mapa topográfico 160×160 y visor 2D de planos/capas con guía de constructor y corte Y en vivo.
- **Overlays 3D CAD y edición directa (`view/render.rs`, `ui/overlays.rs`):**
  - Contornos 3D con test de profundidad, corner brackets, aristas ocultas discontinuas, rejilla infinita por chunks, reglas 3D y cortina/opacidad Before/After.
  - Pincel volumétrico con trazos en un solo undo, línea/flood-fill 3D, HUD de cursor, fantasmas 3D en vivo (Paste/Shapes/Road), nodos de curva arrastrables, handles 3D de selección, orientación rápida (`R`) y popovers de entidad (`Alt+Click`).
- **Productividad e IA en vivo:**
  - Paleta de comandos (`Ctrl+K`, `goto x y z`), menú radial (`Q`), cola de notificaciones (`ToastQueue`), enlace de hover en vivo, pulso radial en celdas modificadas por IA (`live_flash`) y Drag & Drop inteligente (izquierda abrir proyecto / derecha cargar plantilla).

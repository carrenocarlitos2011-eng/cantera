# Rediseño de cantera-gui — plan de implementación

> **Para agentes:** SUB-SKILL REQUERIDA: usar superpowers:subagent-driven-development (recomendado) o superpowers:executing-plans para implementar este plan tarea por tarea. Los pasos usan checkboxes (`- [ ]`).

**Objetivo:** rediseñar la UI de `cantera-gui` con la paleta del logo:
- tema oscuro cálido y tema claro;
- Inter e iconos Phosphor;
- toolbar flotante y secciones colapsables;
- logo en la UI y en la ventana.

Todo sin perder rendimiento.

**Arquitectura:**
- `theme.rs`: paleta, `Visuals`/`Style` y fuentes. Se aplica una sola vez,
  al arrancar y cuando cambia el modo.
- `logo.rs`: geometría pura del logo (polígonos, triángulos, rasterizado del
  icono), sin egui.
- `ui_kit.rs`: widgets reutilizables sin estado.
- `frame_stats.rs`: promedio del tiempo de frame para medir.
- `app.rs` usa estos módulos; su lógica de dominio no cambia.

**Stack:** Rust 2021, eframe/egui 0.38 (wgpu), egui-phosphor 0.15, Inter 4.x (OFL).

**Spec:** `docs/superpowers/specs/2026-12-13-gui-redesign-design.md`

## Restricciones globales

- Paleta oscura:
  - fondos: bg `#16130f`, panel `#1e1a16`, widget `#2a251f`, widget_hover `#342e27`, border `#3a332b`;
  - texto: text `#eae5dc`, text_weak `#9c948a`;
  - acento: accent `#d97742`, accent_hover `#e8895a`, accent_text `#16130f`;
  - viewport: `#2a241e → #121010`;
  - contornos: hover_outline `#eae5dc`, selection `#d97742`;
  - estados: danger `#c4553f`, warning `#d9a441`.
- Paleta clara:
  - fondos: bg `#eae5dc`, panel `#f3efe8`, widget `#e2dcd2`, widget_hover `#d8d0c4`, border `#cfc6b8`;
  - texto: text `#1e1a16`, text_weak `#6b6259`;
  - acento: accent `#d97742`, accent_hover `#c4662f`, accent_text `#16130f`;
  - viewport: `#f3efe8 → #d9d1c4`;
  - contornos: hover_outline `#1e1a16`, selection `#d97742`;
  - estados: danger `#b3412c`, warning `#a8731a`.
- Esquinas de 6 px, `item_spacing` 8×6, `button_padding` 10×5.
- Tamaños de texto: Heading 15 SemiBold, Body 13.5, Button 13.5, Small 11.5,
  Monospace 12.5.
- `theme::apply` y `theme::install_fonts` **nunca** se llaman dentro de
  `ui()` salvo en el frame en que cambia `ThemeMode`.
- `render.rs` solo cambia la constante de resaltado del shader. El pipeline,
  el mesher y el LOD no se tocan.
- No se cambia ninguna lógica de conversión, edición, exportación ni
  scripts. Cada control actual sigue existiendo (se reubica, no se borra).
- Textos nuevos en `i18n::Strings` (EN + ES). Los textos existentes que no se
  tocan se quedan como están.
- Commit en `main` después de cada tarea, con el trailer
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
  - Antes de cada commit: `cargo fmt`, y
    `cargo clippy -p cantera-gui --all-targets -- -D warnings` limpio.

## Puntos de revisión

1. **Settings antiguos:** si un `cantera-settings` guardado no tiene `theme`,
   carga `Dark` sin perder el resto (jars, idioma…). El test va en la
   Tarea 2.
2. **Ventana estrecha (~900 px) con los dos paneles abiertos:** la toolbar
   flotante y la píldora no se encima ni se salen del viewport. La píldora
   se ajusta al ancho (`horizontal_wrapped`) y queda acotada al rect del
   viewport. Se revisa manualmente en la Tarea 10.
3. **Cambiar el tema en caliente:** pasar de Dark a Light en Settings
   repinta todo (paneles, degradado, contornos, logo) en el mismo frame, y
   el modo sobrevive al reinicio. Hay un test en la Tarea 2
   (`Settings` roundtrip con `Light`) y una revisión manual en la Tarea 10.
4. **Clics que atraviesan la UI flotante:** un clic en la toolbar o en la
   píldora **no** debe colocar ni borrar bloques en el viewport, ni orbitar
   la cámara.
   - Se usa `egui::Area` con `Order::Foreground` y el viewport solo actúa si
     `!ctx.is_pointer_over_area()`, o por el orden de las respuestas (lo
     que funcione en egui 0.38).
   - La Tarea 8 añade el helper puro `viewport_accepts_pointer(over_ui: bool) -> bool`
     y lo prueba.
5. **Pantalla vacía + soltar archivo:** con la pantalla vacía nueva, soltar
   un archivo sigue abriéndolo. No se toca `dropped_files`. Se revisa
   manualmente en la Tarea 10.

---

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| Crear `crates/cantera-gui/src/frame_stats.rs` | Promedio móvil del tiempo de frame (sin egui) |
| Crear `crates/cantera-gui/src/theme.rs` | `ThemeMode`, `Palette`, contraste, `apply`, `install_fonts` |
| Crear `crates/cantera-gui/src/logo.rs` | Polígonos del logo, triangulación, escalado y rasterizado RGBA (sin egui) |
| Crear `crates/cantera-gui/src/ui_kit.rs` | `section`, `floating`, `primary_button`, `icon_button`, `chip`, `paint_logo`, `gradient_mesh` |
| Crear `crates/cantera-gui/assets/fonts/{Inter-Regular.ttf, Inter-SemiBold.ttf, OFL.txt}` | Fuentes incluidas |
| Modificar `crates/cantera-gui/Cargo.toml` | `egui-phosphor = "0.15"` |
| Modificar `crates/cantera-gui/src/lib.rs` | Registrar módulos y actualizar el doc-comment |
| Modificar `crates/cantera-gui/src/settings.rs` | Campo `theme: ThemeMode` |
| Modificar `crates/cantera-gui/src/i18n.rs` | Strings nuevos |
| Modificar `crates/cantera-gui/src/main.rs` | Icono de la ventana |
| Modificar `crates/cantera-gui/src/app.rs` | Layout nuevo |
| Modificar `crates/cantera-gui/src/view/render.rs:274` | Constante de resaltado |

---

### Tarea 1: Medición base del tiempo de frame

**Archivos:** crear `src/frame_stats.rs`; modificar `src/lib.rs`, `src/app.rs` (struct, `new`, `ui`).

**Interfaces:**
- Produce:
  - `pub struct FrameStats` con `new(window: usize) -> Self`,
    `push(&mut self, dt_secs: f32)` y `mean_ms(&self) -> Option<f32>`
    (`None` sin muestras);
  - campo `CanteraApp::fps: Option<FrameStats>`, que es `Some(FrameStats::new(120))`
    si `std::env::var_os("CANTERA_FPS").is_some()`.

- [ ] **Paso 1: tests que fallan** en `frame_stats.rs`:
  - `empty_has_no_mean`: `FrameStats::new(3).mean_ms() == None`.
  - `mean_of_window`: push 0.010, 0.020, 0.030 → `mean_ms() == Some(20.0)`
    (tolerancia 1e-3).
  - `old_samples_drop_out`: con window 2, push 0.010, 0.020, 0.040 → `Some(30.0)`.
- [ ] **Paso 2:** `cargo test -p cantera-gui frame_stats`: FALLA (no compila).
- [ ] **Paso 3: implementar** con un `VecDeque<f32>` acotado a `window`.
  Registrar `pub mod frame_stats;` en `lib.rs`.
- [ ] **Paso 4: conectar en `app.rs`.** Al inicio de `ui()`, si `self.fps` es
  `Some`:
  - `push(ctx.input(|i| i.unstable_dt))`;
  - `ctx.request_repaint()` para medir con repintado continuo;
  - pintar `format!("{:.2} ms", mean)` arriba a la derecha con
    `ctx.debug_painter()`.
  - Sin la variable de entorno no hace nada.
- [ ] **Paso 5:** `cargo test -p cantera-gui` en verde.
- [ ] **Paso 6: medición base.**
  - Comandos:
    `cargo build --release -p cantera-gui`, luego
    `$env:CANTERA_FPS=1; ./target/release/cantera-gui.exe <modelo grande>`.
  - Modelo: el `.glb` más grande en `local/`; si no hay ninguno, `Duck.glb`
    con tamaño 512.
  - Orbitar 10 s y anotar el ms promedio estable en
    `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md` (modelo,
    tamaño, ms, GPU).
- [ ] **Paso 7: commit** `feat(gui): CANTERA_FPS frame-time overlay for performance checks`.

### Tarea 2: Paletas, `ThemeMode` y estilo

**Archivos:** crear `src/theme.rs`; modificar `src/lib.rs`, `src/settings.rs`.

**Interfaces:**
- Produce:
  - `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] pub enum ThemeMode { #[default] Dark, Light }`
    con `ALL: [ThemeMode; 2]`;
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct Palette { bg, panel, widget, widget_hover, border, text, text_weak, accent, accent_hover, accent_text, viewport_top, viewport_bottom, hover_outline, selection, danger, warning: Color32 }`;
  - `Palette::dark()`, `Palette::light()` y `ThemeMode::palette(self) -> Palette`;
  - `pub fn contrast(a: Color32, b: Color32) -> f32`: razón de contraste WCAG;
  - `pub fn apply(ctx: &egui::Context, mode: ThemeMode)`;
  - `Settings::theme: ThemeMode`.

- [ ] **Paso 1: tests que fallan** en `theme.rs`:
  - `contrast_black_white_is_21`: `contrast(BLACK, WHITE)` ≈ 21.0 (±0.01).
  - `palettes_meet_contrast`: para `dark()` y `light()`:
    - text/bg ≥ 4.5;
    - text/panel ≥ 4.5;
    - accent_text/accent ≥ 4.5;
    - text_weak/panel ≥ 3.0.
  - `dark_uses_brand_colors`: `dark().text == Color32::from_rgb(0xea,0xe5,0xdc)`
    y `dark().accent == Color32::from_rgb(0xd9,0x77,0x42)`.

  En `settings.rs`:
  - `old_settings_without_theme_load_dark`:
    `serde_json::from_str::<Settings>(r#"{"locale":"Es","first_run_done":true}"#)`
    → `theme == Dark`, `locale == Es`, `first_run_done == true`.
  - Ampliar `settings_roundtrip_json` para que use `theme: ThemeMode::Light`.
- [ ] **Paso 2:** `cargo test -p cantera-gui theme settings`: FALLA.
- [ ] **Paso 3: implementar** `contrast` con la luminancia relativa sRGB:
  `(L1+0.05)/(L2+0.05)`, con el mayor arriba.
  - Las paletas usan los valores de las Restricciones globales.
  - Si algún par de colores no pasa el test, se ajusta el valor de esa
    paleta en el código y en este plan.
- [ ] **Paso 4: implementar `apply`.**
  - Base: `Visuals::dark()` o `Visuals::light()`. Encima se fijan:
    - `panel_fill = panel`, `window_fill = panel`, `extreme_bg_color = bg`,
      `faint_bg_color = widget`;
    - `window_stroke = 1px border`, `override_text_color = Some(text)`;
    - `selection.bg_fill = accent`, `selection.stroke = accent_text`;
    - `hyperlink_color = accent`;
    - `widgets.{noninteractive, inactive, hovered, active, open}`: `bg_fill`
      y `weak_bg_fill` con widget/widget_hover/accent, `bg_stroke` con
      border, o accent en hovered/active, y `corner_radius = 6`;
    - `window_corner_radius = 8`, `menu_corner_radius = 6`.
  - Luego `ctx.style_mut()` con espaciado y `text_styles` según las
    Restricciones globales. Heading en `FontFamily::Name("semibold")`.
  - Tanto `apply` como Heading en semibold requieren la familia de la
    Tarea 3. Hasta entonces, Heading usa `Proportional`; la Tarea 3 lo
    cambia.
- [ ] **Paso 5:** añadir `pub theme: ThemeMode` en `Settings` (va después de
  `locale`; `#[serde(default)]` ya está en el struct).
- [ ] **Paso 6:** `cargo test -p cantera-gui` en verde.
- [ ] **Paso 7: commit** `feat(gui): brand palettes, ThemeMode setting and egui style`.

### Tarea 3: Fuentes (Inter + Phosphor)

**Archivos:** crear `assets/fonts/Inter-Regular.ttf`, `assets/fonts/Inter-SemiBold.ttf`, `assets/fonts/OFL.txt`; modificar `Cargo.toml` y `src/theme.rs`.

**Interfaces:**
- Produce:
  - `pub fn font_definitions() -> egui::FontDefinitions`;
  - `pub fn install_fonts(ctx: &egui::Context)`, que llama a `ctx.set_fonts(font_definitions())`;
  - `pub const SEMIBOLD: &str = "semibold"`.
- Los iconos se usan como `egui_phosphor::regular::NOMBRE` (`&str`).

- [ ] **Paso 1: obtener las fuentes.**
  - Descargar el zip de Inter 4.x desde `https://github.com/rsms/inter/releases`
    a un directorio vacío del scratchpad.
  - Copiar `extras/ttf/Inter-Regular.ttf`, `extras/ttf/Inter-SemiBold.ttf` y
    `LICENSE.txt` (como `OFL.txt`).
- [ ] **Paso 2:** añadir `egui-phosphor = "0.15"` en `[dependencies]`. Es
  compatible: depende de `egui 0.38`.
- [ ] **Paso 3: test que falla** `fonts_have_inter_semibold_and_icons`:
  `font_definitions()` cumple que
  - `font_data` contiene `"Inter-Regular"`, `"Inter-SemiBold"` y `"phosphor"`;
  - `families[&Proportional][0] == "Inter-Regular"`;
  - `families[&Proportional]` contiene `"phosphor"`;
  - `families[&Name(SEMIBOLD.into())]` empieza con `"Inter-SemiBold"` y
    contiene `"phosphor"`.
- [ ] **Paso 4:** `cargo test -p cantera-gui fonts`: FALLA.
- [ ] **Paso 5: implementar.**
  - Partir de `FontDefinitions::default()`.
  - Insertar Inter con `include_bytes!("../assets/fonts/…")` (con
    `Arc<FontData>`) al principio de Proportional.
  - Llamar a `egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular)`.
  - Crear la familia SEMIBOLD = [Inter-SemiBold, …resto de Proportional].
  - Cambiar Heading a `FontFamily::Name(SEMIBOLD.into())`.
- [ ] **Paso 6:** `cargo test -p cantera-gui` en verde.
- [ ] **Paso 7: commit** `feat(gui): bundle Inter and Phosphor icon fonts`.

### Tarea 4: Geometría del logo e icono de ventana

**Archivos:** crear `src/logo.rs`; modificar `src/lib.rs` y `src/main.rs`.

**Interfaces:**
- Produce (sin egui, con `glam::Vec2`):
  - `pub const VIEWBOX: [f32; 4] = [298.0, 242.0, 675.0, 739.0]` (x, y, w, h);
  - `pub enum Part { Body, Block }`;
  - `pub const POLYGONS: [(Part, &[[f32; 2]]); 8]`: los 8 polígonos de
    `cantera-art/logo.svg` en orden. Los 3 primeros son `Body` y los 5
    siguientes `Block`;
  - `pub fn triangles(poly: &[[f32; 2]]) -> Vec<[usize; 3]>`: ear clipping
    (sirve para los no convexos);
  - `pub fn fit(min: Vec2, size: Vec2) -> impl Fn([f32; 2]) -> Vec2`: escala
    uniforme centrada del viewBox dentro del rect;
  - `pub fn rasterize(size: u32, body: [u8; 4], block: [u8; 4]) -> Vec<u8>`:
    RGBA, fondo transparente.

- [ ] **Paso 1: tests que fallan:**
  - `triangulation_preserves_area`: para cada polígono de `POLYGONS`, la suma
    de las áreas de sus triángulos es igual al área por shoelace (±0.5 %).
    Debe cubrir el polígono en C de 8 vértices.
  - `fit_keeps_logo_inside_rect`: con `fit(Vec2::new(10.,20.), Vec2::new(100.,50.))`,
    todos los vértices quedan dentro de `[10,110]×[20,70]`.
  - `raster_has_both_colors_and_transparent_corner`:
    `rasterize(64, body, block)` tiene longitud 64·64·4, el píxel (0,0) tiene
    alfa 0 y existen píxeles opacos con color `body` y con color `block`.
- [ ] **Paso 2:** `cargo test -p cantera-gui logo`: FALLA.
- [ ] **Paso 3: implementar.**
  - `triangles`: ear clipping estándar, O(n²), con n ≤ 8.
  - `rasterize`: por cada píxel, 4×4 submuestras con punto-en-polígono
    (par-impar) sobre los polígonos escalados con `fit`. Alfa = fracción
    cubierta y color = el de la parte que cubre.
- [ ] **Paso 4: icono en `main.rs`.**
  `.with_icon(Arc::new(egui::IconData { rgba: logo::rasterize(256, [0xea,0xe5,0xdc,255], [0xd9,0x77,0x42,255]), width: 256, height: 256 }))`
  en el `ViewportBuilder`.
- [ ] **Paso 5:** `cargo test -p cantera-gui` en verde y `cargo run -p cantera-gui`
  muestra el icono en la barra de tareas.
- [ ] **Paso 6: commit** `feat(gui): vector logo geometry and window icon`.

### Tarea 5: `ui_kit` — widgets reutilizables

**Archivos:** crear `src/ui_kit.rs`; modificar `src/lib.rs`, cuyo doc-comment
pasa a decir que `app`, `theme`, `ui_kit` y `view::render` contienen código
egui/wgpu.

**Interfaces:**
- Consume: `Palette` (Tarea 2) y `logo::{POLYGONS, Part, triangles, fit}` (Tarea 4).
- Produce:
  - `pub fn gradient_mesh(rect: Rect, top: Color32, bottom: Color32) -> egui::Mesh`;
  - `pub fn paint_logo(painter: &egui::Painter, rect: Rect, body: Color32, block: Color32)`;
  - `pub fn logo_mesh(rect: Rect, body: Color32, block: Color32) -> egui::Mesh`,
    la versión probable que usa `paint_logo`;
  - `pub fn section<R>(ui: &mut Ui, id: &str, title: &str, default_open: bool, body: impl FnOnce(&mut Ui) -> R)`;
  - `pub fn floating<R>(ctx: &egui::Context, id: &str, pos: egui::Pos2, pivot: egui::Align2, pal: &Palette, body: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R>`;
  - `pub fn primary_button(ui: &mut Ui, pal: &Palette, label: &str) -> Response`;
  - `pub fn icon_button(ui: &mut Ui, pal: &Palette, icon: &str, selected: bool, tooltip: &str) -> Response`;
  - `pub fn chip(ui: &mut Ui, text: &str, fill: Color32, text_color: Color32) -> Response`.

- [ ] **Paso 1: tests que fallan:**
  - `gradient_is_one_quad`: `gradient_mesh` tiene 4 vértices y 6 índices; los
    vértices de arriba tienen color `top` y los de abajo `bottom`.
  - `logo_mesh_stays_in_rect`: todos los vértices quedan dentro del rect.
    Los colores son solo `body` y `block`, y hay vértices de ambos.
- [ ] **Paso 2:** `cargo test -p cantera-gui ui_kit`: FALLA.
- [ ] **Paso 3: implementar.**
  - `floating`: `egui::Area::new(id.into()).order(Order::Foreground).fixed_pos(pos).pivot(pivot)`
    con `Frame::new().fill(pal.panel).stroke((1.0, pal.border)).corner_radius(8).inner_margin(6).shadow(Shadow { offset: [0,2], blur: 8, spread: 0, color: black alpha 60 })`.
  - `icon_button`: `Button::new(RichText::new(icon).size(18.0)).min_size(vec2(32.,32.)).selected(selected)`
    más `on_hover_text`. Cuando está seleccionado, el fill es accent y el
    texto accent_text.
  - `primary_button`: `Button::new(RichText::new(label).color(pal.accent_text).strong()).fill(pal.accent)`.
  - `section`: `CollapsingHeader::new(RichText::new(title).family(FontFamily::Name(SEMIBOLD.into())))`
    con `.id_salt(id).default_open(default_open)`.
- [ ] **Paso 4:** `cargo test -p cantera-gui` en verde.
- [ ] **Paso 5: commit** `feat(gui): ui_kit widgets, gradient and logo painter`.

### Tarea 6: Conectar el tema a la app (Settings, i18n y colores)

**Archivos:** modificar `src/app.rs`, `src/i18n.rs` y `src/view/render.rs:274`.

**Interfaces:**
- Consume: `theme::{apply, install_fonts, ThemeMode}`.
- Produce:
  - campos `CanteraApp::theme: ThemeMode`, `applied_theme: Option<ThemeMode>`
    y `fn pal(&self) -> Palette`;
  - strings nuevos en `Strings`: `appearance`, `theme_dark`, `theme_light`,
    `drop_here`, `formats_hint`, `open_button`, `section_model`,
    `section_size`, `section_fill`, `section_blocks`, `section_version`,
    `conversion`, `materials`, `tools`.

- [ ] **Paso 1: test que falla** en `i18n.rs`: `new_strings_are_translated`
  comprueba que en `EN` y `ES` cada campo nuevo no está vacío y que
  `EN.drop_here != ES.drop_here`.
- [ ] **Paso 2:** `cargo test -p cantera-gui i18n`: FALLA.
- [ ] **Paso 3: añadir los strings.**

  | Campo | EN | ES |
  |---|---|---|
  | `appearance` | "Appearance" | "Apariencia" |
  | `theme_dark` | "Dark" | "Oscuro" |
  | `theme_light` | "Light" | "Claro" |
  | `drop_here` | "Drop a model or script here" | "Arrastra un modelo o script aquí" |
  | `formats_hint` | ".glb .gltf .obj .stl · .schem .litematic · .py · .cantera" | (igual) |
  | `open_button` | "Open…" | "Abrir…" |
  | `section_model` | "Model" | "Modelo" |
  | `section_size` | "Size & orientation" | "Tamaño y orientación" |
  | `section_fill` | "Fill" | "Relleno" |
  | `section_blocks` | "Blocks" | "Bloques" |
  | `section_version` | "Minecraft version" | "Versión de Minecraft" |
  | `conversion` | "Conversion" | "Conversión" |
  | `materials` | "Materials" | "Materiales" |
  | `tools` | "Tools" | "Herramientas" |

- [ ] **Paso 4: conectar el tema en `app.rs`.**
  - En `new`: llamar a `install_fonts(&cc.egui_ctx)` y cargar `theme`
    desde settings.
  - Al inicio de `ui()`: `if self.applied_theme != Some(self.theme) { theme::apply(&ctx, self.theme); self.applied_theme = Some(self.theme); }`.
  - `settings()` incluye `theme`.
- [ ] **Paso 5: Settings.** Debajo de la fila de idioma, una fila
  `s.appearance` con `selectable_value` para cada `ThemeMode::ALL`
  (etiquetas `theme_dark` / `theme_light`).
- [ ] **Paso 6: colores de la paleta.**
  - Borrar las constantes `HOVER_COLOR` y `SELECTION_COLOR`; el contorno de
    hover usa `pal.hover_outline` y el de selección `pal.selection`.
  - Sustituir los colores fijos de `app.rs`:
    - `(200,60,60)`, `(220,80,80)` y `(120,30,30)` → `pal.danger`;
    - `(230,170,40)` y `(200,150,0)` → `pal.warning`;
    - el texto blanco del banner → `pal.accent_text`.
- [ ] **Paso 7: shader.** En `render.rs:274`, `vec3<f32>(1.0, 0.85, 0.1)` pasa
  a `vec3<f32>(0.851, 0.467, 0.259)`. Es el naranja de la marca en sRGB
  normalizado, el mismo espacio que la constante actual, porque `OUTPUT`
  convierte después.
- [ ] **Paso 8:** `cargo test -p cantera-gui` en verde (incluye
  `shader_is_valid_wgsl`). `cargo run` muestra el tema oscuro y cambiar a
  Claro en Settings repinta.
- [ ] **Paso 9: commit** `feat(gui): apply brand theme, theme switch in settings, palette colors`.

### Tarea 7: Barra superior y barra de estado

**Archivos:** modificar `src/app.rs` (`menu_bar`, `status_bar`).

**Interfaces:**
- Consume: `ui_kit::{paint_logo, primary_button, chip}` y `egui_phosphor::regular`.

- [ ] **Paso 1: `menu_bar`.**
  - Antes de los menús: logo de 18×18 (`allocate_exact_size` + `paint_logo`
    con `pal.text` / `pal.accent`) y luego "cantera" en SemiBold.
  - Iconos delante de cada entrada:
    - FOLDER_OPEN = Open, FLOPPY_DISK = Save, EXPORT = Export,
      GLOBE = Export world, SQUARES_FOUR = Export parts, GEAR = Settings;
    - ARROW_COUNTER_CLOCKWISE = Undo, ARROW_CLOCKWISE = Redo;
    - CORNERS_OUT = Frame model, EYE = Show original.
  - Al final, `ui.with_layout(right_to_left)` con
    `primary_button(format!("{} {}", EXPORT, s.export))`. Está habilitado
    con la misma condición que hoy (`world.is_some() && !exporting`) y llama
    a `export_dialog()`.
- [ ] **Paso 2: `status_bar`.**
  - Quitar el botón Export.
  - Tamaño y bloques en `small` con texto tenue.
  - La barra de progreso con `.fill(pal.accent)`.
  - El contador de avisos como `chip` clicable (fill `pal.warning`, texto
    `pal.accent_text`), que cambia `show_warnings`.
  - "Flat colors · Configure textures…" pasa a `ui.link`.
- [ ] **Paso 3:** `cargo test -p cantera-gui` en verde; `cargo run` con un
  modelo: Export arriba a la derecha funciona y abre el diálogo.
- [ ] **Paso 4: commit** `feat(gui): branded top bar with export button and compact status bar`.

### Tarea 8: Viewport — degradado, toolbar flotante, píldora, banners y pantalla vacía

**Archivos:** modificar `src/app.rs` (`viewport`, `toolbar`, `brush_row`, `selection_row`, `banners`, `ui`).

**Interfaces:**
- Consume: `ui_kit::{gradient_mesh, floating, icon_button, chip, paint_logo, primary_button}`.
- Produce:
  - `fn tool_icon(tool: Tool) -> &'static str` en `app.rs`:
    Orbit=ARROWS_CLOCKWISE, Place=CUBE, Remove=ERASER, Paint=PAINT_BRUSH,
    Eyedropper=EYEDROPPER, Select=SELECTION;
  - `pub fn viewport_accepts_pointer(over_ui: bool) -> bool` en `tools.rs`,
    que es simplemente `!over_ui`.

- [ ] **Paso 1: tests que fallan.**
  - En `tools.rs`: `floating_ui_blocks_viewport_clicks` comprueba que
    `!viewport_accepts_pointer(true)` y que `viewport_accepts_pointer(false)`.
  - En `app.rs`: `every_tool_has_a_distinct_icon` comprueba que los 6
    `tool_icon` de `Tool::ALL` son distintos y no están vacíos.
- [ ] **Paso 2:** `cargo test -p cantera-gui`: FALLA.
- [ ] **Paso 3: implementar.**
  - `CentralPanel` con `.frame(Frame::NONE)`.
  - En `viewport`:
    1. `allocate_exact_size`.
    2. `painter.add(gradient_mesh(rect, pal.viewport_top, pal.viewport_bottom))`.
    3. Si no hay mundo, la **pantalla vacía**:
       - logo de 120 px centrado 40 px por encima del centro;
       - debajo, `drop_here` en Heading y `formats_hint` en tenue;
       - `primary_button(open_button)` → `pick_model()`;
       - todo con `ui.scope_builder(UiBuilder::new().max_rect(...))` y
         layout top-down centrado;
       - luego `return`.
    4. Callback de la escena y contornos como hoy.
    5. **Toolbar**: `floating(ctx, "tools", rect.left_top() + vec2(12,12), LEFT_TOP, …)`.
       - Columna vertical con `icon_button(tool_icon(t), self.tool == t, format!("{label} · Shortcut: {hint}"))`
         por herramienta. Clic → `self.tool = t`.
       - Separador.
       - Botón del bloque activo: muestra de 20 px con `paint_swatch` y el
         tooltip `Block: {short_id}`. Clic → abre el picker igual que hoy.
    6. **Píldora**: si `tool.uses_brush()` o
       `tool == Select || selection.is_some()`:
       `floating(ctx, "tool_options", rect.center_top() + vec2(0,12), CENTER_TOP, …)`
       con `brush_row` y/o `selection_row` dentro de un `ui.horizontal_wrapped`,
       con `set_max_width(rect.width() - 120.0)`.
    7. **Banners**: `floating(ctx, "banners", rect.center_bottom() - vec2(0,12), CENTER_BOTTOM, …)`
       - error con fill `pal.danger` y Dismiss;
       - vista limitada en `pal.warning`.
  - La función `toolbar` desaparece; su contenido queda en el punto 5.
  - El viewport solo procesa clic, arrastre y scroll si
    `viewport_accepts_pointer(ctx.is_pointer_over_area())`.
    - Comprobar que `is_pointer_over_area` es `false` sobre los paneles
      laterales gracias al recorte del rect. Si no, usar
      `ctx.layer_id_at(pos)` para mirar si la capa bajo el puntero es de
      orden Foreground.
- [ ] **Paso 4:** `cargo test -p cantera-gui` en verde.
- [ ] **Paso 5: revisión manual con `cargo run`.**
  - Hacer clic en un icono de la toolbar con Place activo **no** coloca un
    bloque.
  - Los atajos de teclado 1-5 y Esc siguen funcionando.
  - La píldora aparece y desaparece al cambiar de herramienta.
  - La pantalla vacía tiene el logo y Abrir… funciona.
- [ ] **Paso 6: commit** `feat(gui): gradient viewport, floating tool rail, contextual options pill and empty state`.

### Tarea 9: Paneles laterales y ventanas

**Archivos:** modificar `src/app.rs` (`conversion_panel`, `materials_panel`, `first_run_window`, `script_panel`).

**Interfaces:**
- Consume: `ui_kit::{section, chip, icon_button, paint_logo}`.

- [ ] **Paso 1: `conversion_panel`.** Título `s.conversion`. El cuerpo actual
  se reparte, sin cambiar la lógica, en:
  - `section("model", section_model, true)`: archivo actual o texto de
    "No model yet", y el aviso de schematic;
  - `section("size", section_size, true)`: radios de modo, valor y Up axis;
  - `section("fill", section_fill, true)`: Fill e interior;
  - `section("blocks", section_blocks, true)`: Palette, Force one block y
    Color table;
  - `section("version", section_version, false)`: `version_combo`.

  El `return` temprano del schematic se conserva: muestra Model y Version.
  Se quitan los `ui.separator()` que las secciones sustituyen.
- [ ] **Paso 2: `materials_panel`.**
  - Título `s.materials`, con el icono `COPY` (tooltip "Copy list") a la
    derecha del título.
  - El buscador con el icono `MAGNIFYING_GLASS` como hint
    (`TextEdit::singleline(..).hint_text(...)`).
  - El material seleccionado dentro de un `Frame` con fill `pal.widget` y
    esquinas de 6 px.
  - Las filas: muestra de 20 px y `ui.set_min_height(24.0)` en cada fila.
- [ ] **Paso 3: ventanas.**
  - `first_run_window`: logo de 64 px centrado arriba del texto, y
    "Use selected" pasa a `primary_button`.
  - Los colores de `script_panel` ya cambiaron en la Tarea 6; aquí solo se
    comprueba que no queda ningún `Color32::from_rgb` fijo en `app.rs`:
    `grep -n "from_rgb" src/app.rs` → vacío.
- [ ] **Paso 4:** `cargo test -p cantera-gui` en verde y `cargo run` revisado
  en Dark y Light.
- [ ] **Paso 5: commit** `feat(gui): collapsible conversion sections, materials cards and branded first-run`.

### Tarea 10: Verificación final, medición y documentación

**Archivos:** modificar `docs/superpowers/plans/2026-12-13-gui-redesign-medicion.md`, `CHANGELOG.md` y `README.md` (sección del desktop app, si describe la UI).

- [ ] **Paso 1:**
  - `cargo fmt --all --check`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo test --workspace`.

  Todo debe salir limpio y en verde.
- [ ] **Paso 2: medición final.** Mismo modelo, tamaño y procedimiento que
  en la Tarea 1 (build release, `CANTERA_FPS=1`). Anotar el resultado junto
  al de la base.
  - Criterio: diferencia ≤ 5 %.
  - Si es peor, perfilar antes de seguir (lo más probable: un `apply` que
    se ejecuta en cada frame o `request_repaint` de más).
- [ ] **Paso 3: revisión manual de los Puntos de revisión 2, 3 y 5.**
  - Ventana de 900 px.
  - Cambio de tema en caliente, y reiniciar para confirmar que se mantiene.
  - Soltar un archivo sobre la pantalla vacía.
- [ ] **Paso 4: capturas** de cuatro estados: pantalla vacía en Dark, modelo
  en Dark, modelo en Light, y Place activo con la píldora.
  - Se guardan en el scratchpad y se le enseñan a Ian.
- [ ] **Paso 5: documentación.**
  - Entrada en `CHANGELOG.md`: nuevo tema y layout, `CANTERA_FPS`.
  - En el README, mencionar el selector Dark/Light si el README describe
    Settings.
- [ ] **Paso 6: commit** `docs: changelog and measurements for the gui redesign`.

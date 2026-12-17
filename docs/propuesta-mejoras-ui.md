# Propuesta integral de rediseño, dinamismo y estética UI (`cantera-gui`)

Diagnóstico profundo de la interfaz actual (`egui` + `wgpu` en `crates/cantera-gui`) y **58 propuestas concretas** diseñadas para transformar `cantera-gui` en una aplicación **mucho más dinámica, interactiva, vistosa, limpia en sus nombres y totalmente personalizable en tamaños**.

> **Alcance:** documento de diseño y propuesta (no se ha modificado ningún archivo de código fuente).

---

## Diagnóstico rápido del estado actual

Tras analizar `theme.rs`, `ui_kit.rs`, `i18n.rs`, `settings.rs`, `tools.rs`, `thumbs.rs`, `view/camera.rs`, `view/render.rs` (shaders WGSL), `panels/*` y `app.rs`, los puntos principales a superar son:

1. **Tamaños rígidos y layout fijo:** fuentes estáticas (`13.5 px`), botones de herramientas fijos (`32×32 px`), filas de materiales fijas (`30 px`), ventanas bloqueadas con `.resizable(false)` y listas con topes pequeños (`120 px` – `300 px`). Los paneles laterales no se pueden plegar ni se guardan disposiciones por tarea.
2. **Mezcla de idiomas («spanglish») e IDs crudos:** más de 70 textos siguen escritos directamente en inglés dentro de `app.rs` y `tools.rs`, y los bloques se muestran con identificadores internos (`polished_blackstone_brick_stairs[facing=north,half=top]`) en vez de nombres humanos limpios.
3. **Interacción 3D estática y limitada:** la cámara salta sin transición suave, no existe modo vuelo para entrar en interiores, el contorno del pincel (`outline_cells`) dibuja `1×1×1` aunque el radio sea `9×9×9`, arrastrar con clic izquierdo siempre orbita en lugar de pintar/colocar seguido, y las líneas de selección (`paint_box_outline`) se pintan en 2D sin profundidad.
4. **Shaders y superficies planas:** toda la interfaz usa el mismo fondo `pal.panel`, las muestras de *Materiales* recortan solo la cara superior 2D plana (`uvs[2]`), los bloques luminosos (lava, faroles, glowstone) se sombrean oscuros sin emisión, el agua carece de reflejo Fresnel y muchos formularios piden escribir IDs en cajas de texto simples.

---

## A. Personalización de tamaños, escalas y distribución (1–8)

### 1. Escala global de interfaz y perfiles de densidad
- **Problema actual:** `theme::apply` fija tamaños absolutos (`Heading 16`, `Body 13.5`, `Small 11.5`, espaciado `8×6`) sin ajuste para pantallas 1440p/4K o portátiles compactos.
- **Propuesta:** añadir en *Ajustes → Apariencia* un deslizador de **Escala global** (`80 %` – `150 %`, más atajos `Ctrl +`, `Ctrl -`, `Ctrl 0`) y tres modos de densidad (**Compacta**, **Normal**, **Cómoda**) que escalen fuentes, `item_spacing`, márgenes y radios de esquina proporcionalmente.

### 2. Paneles laterales plegables, límites proporcionales y modo «Solo Visor» (Zen)
- **Problema actual:** `Panel::left("conversion")` y `Panel::right("materials")` (`app.rs:5094-5107`) permanecen siempre abiertos; en ventanas medianas se comen más de `520 px` horizontales.
- **Propuesta:** añadir botones de pliegue animado (`⟨` / `⟩`) en los encabezados de cada panel, atajos `Ctrl+1` (izquierdo), `Ctrl+2` (derecho), `Ctrl+3` (inferior), límite máximo del `35 %` de la ventana por panel y modo **Solo Visor / Zen** (`Tab` o `F11`) que despeje el 100 % del área 3D.

### 3. Espacios de trabajo (*Workspaces*) y persistencia completa del layout
- **Problema actual:** `Settings` no recuerda qué paneles plegaste ni ofrece configuraciones según la tarea.
- **Propuesta:** guardar anchos, alturas y estado abierto/cerrado de cada panel en `Settings`, e incluir un conmutador rápido de espacios de trabajo en la barra superior: **Conversión 3D**, **Construcción**, **Scripting / IA** y **Presentación**.

### 4. Zoom continuo de miniaturas y selector Lista / Cuadrícula
- **Problema actual:** `MATERIAL_ROW = 30.0` (icono `20 px`), `active_picker` (`24 px`) y `replace_window` (`36 px`) tienen tamaños inamovibles.
- **Propuesta:** incorporar en **Materiales** y en el **Catálogo de bloques** un deslizador de tamaño de muestra (`20 px` a `72 px`) y un botón para alternar entre **Lista detallada** y **Mosaico de miniaturas**.

### 5. Ventanas emergentes redimensionables y rejillas adaptativas
- **Problema actual:** `shape_window`, `terrain_window`, `weather_window`, `render_window`, `road_window`, `paste_window` y `stats_window` bloquean el tamaño con `.resizable(false)`, y ventanas como *Estandarte* fijan `idx % 8 == 7` columnas y `max_height(120.0 / 176.0)`.
- **Propuesta:** activar `.resizable(true)` con `min_size` cuidados, hacer que las listas crezcan con el alto disponible de la ventana y recalcular dinámicamente el número de columnas según `ui.available_width()`.

### 6. Barra de herramientas flotante configurable en tamaño, orientación y anclaje
- **Problema actual:** `tool_rail` (`app.rs:3266`) es fija (`32×32 px`), vertical y anclada arriba a la izquierda.
- **Propuesta:** permitir elegir tamaño de iconos (**28 px**, **36 px**, **44 px**), alternar orientación **Vertical / Horizontal**, mostrar etiquetas opcionales junto al icono para principiantes y acoplarla magnéticamente a cualquier borde del visor (izquierda, arriba o estilo *dock* inferior centrado).

### 7. Píldora de opciones en un solo renglón con desplegable avanzado
- **Problema actual:** `options_pill` (`app.rs:3304`) apila hasta 4 filas cuando coinciden pincel y selección activa, invadiendo el visor.
- **Propuesta:** condensar la píldora a una sola barra esbelta con los controles inmediatos y agrupar coordenadas finas `Desde/Hasta` y opciones de ancla de plantilla dentro de un popover `▾` limpio.

### 8. Consola Python redimensionable, acoplable y con zoom de código
- **Problema actual:** en `agent_window` (`app.rs:4545`) el editor tiene `desired_rows(8)` fijo.
- **Propuesta:** permitir estirar libremente la consola, cambiar el tamaño de fuente monoespaciada (`11` – `20 px` o `Ctrl + Rueda` sobre el código) y alternar con un clic entre **Ventana flotante** y **Pestaña acoplada en el panel inferior**.

---

## B. Limpieza visual, mejores nombres e idioma coherente (9–16)

### 9. Eliminación total del «spanglish» (100 % en `i18n.rs`)
- **Problema actual:** en modo Español aparecen decenas de textos fijos en inglés repartidos por `app.rs` y `tools.rs` (`"Longest side"`, `"Hollow"`, `"Palette"`, `"Bundled"`, `"Replace…"`, `"Exclude"`, `"Highlight"`, `"Brush"`, `"Mirror"`, `"Output"`, `"Checks"`, `"Discard edits?"`, `"Sampling surface"`).
- **Propuesta:** centralizar todas las etiquetas, tooltips, filtros de diálogos de archivo y mensajes de progreso en `i18n.rs`, respaldado por un test que impida cadenas de interfaz fuera del módulo de traducción.

### 10. Nombres humanos oficiales de bloques y estados en chips separados
- **Problema actual:** `short_id` solo quita `"minecraft:"`, dejando cadenas técnicas como `waxed_weathered_cut_copper_stairs[facing=east,half=bottom]` o códigos de estandarte (`stripe_bottom`) y tintes (`light_gray`).
- **Propuesta:**
  - Leer `assets/minecraft/lang/es_es.json` y `en_us.json` directamente del `.jar` configurado para mostrar nombres naturales (*«Escaleras de cobre cortado degradado encerado»*); sin jar, convertir `snake_case` a texto limpio legible.
  - Mostrar las propiedades (`Este`, `Inferior`, `Acuoso`) como pequeños **chips discretos** al lado del nombre, manteniendo la búsqueda dual (encuentra tanto `"ladrillos"` como `"stone_bricks"`).

### 11. Glosario renovado de menús, herramientas y paneles
- **Problema actual:** nombres inconsistentes o poco expresivos (`Path` abre la ventana `Camino`; `Weather…` se traduce como `Envejecer…`; coexisten `Checks` y `Revisar`; `.nbt (48)` resulta críptico).
- **Propuesta de renombrado:**

| Actual | Nuevo nombre (ES) | Nuevo nombre (EN) | Mejora lograda |
|---|---|---|---|
| `Conversion` (siempre fijo) | **Origen y conversión** / **Script activo** | **Source & Conversion** / **Active Script** | Cambia según el tipo de archivo cargado |
| `Longest side` | **Lado mayor** | **Longest side** | Breve y natural |
| `Force one block (empty = match colors)` | **Bloque único** *(hint: «Auto: igualar colores»)* | **Single block** *(hint: «Auto: match colors»)* | Quita paréntesis largos del título |
| `Interior block (empty = most used)` | **Relleno interior** *(hint: «Auto: bloque dominante»)* | **Interior fill** *(hint: «Auto: dominant block»)* | Formulario mucho más limpio |
| `Path` / `Camino` | **Trazar camino** | **Road Path** | Coherencia entre herramienta y ventana |
| `Paste` | **Estampar plantilla** | **Stamp Template** | Coincide con su icono de sello y no se confunde con texto |
| `Weather…` / `Envejecer…` | **Clima y desgaste…** | **Weathering…** | Abarca nieve, musgo y grietas |
| `Shape…` / `Forma…` | **Generar forma…** | **Build Shape…** | Expresa acción constructiva |
| `Review` + `Checks` | **Diagnóstico** | **Diagnostics** | Unifica las dos pestañas duplicadas |
| `Inspect` → `Summary` / `Slice` | **Inspección** → **Capas** / **Plano de corte** | **Inspect** → **Layers** / **Cross-section** | Nombres directos y autoexplicativos |
| `Output` | **Registro** | **Output Log** | Más claro junto a *Errores* |
| `Export structure .nbt tiles (48)…` | **Piezas Structure Block (.nbt, 48³)…** | **Structure Block tiles (.nbt, 48³)…** | Aclara el límite de 48×48×48 |
| `Agent…` / `Pending hand edits` | **Puente IA (MCP)…** / **Cambios manuales** | **AI Bridge (MCP)…** / **Manual edits** | Menos jerga interna |

### 12. Panel izquierdo inteligente según el contexto
- **Problema actual:** al abrir un `.py`, el panel izquierdo sigue mostrando opciones de voxelización de mallas 3D que no afectan al script.
- **Propuesta:** conmutar automáticamente el contenido del panel izquierdo según el origen: **Conversión de malla 3D** (para `.glb/.obj/.stl`), **Control de Script Python** (ejecución, auto-recarga, módulos vigilados, tiempos y parámetros expuestos del script) o **Propiedades de Construcción** (para `.schem/.litematic` o terrenos nuevos).

### 13. Menú Archivo despejado y Hub visual de Exportación
- **Problema actual:** `Archivo` acumula 9 entradas seguidas con 5 tipos distintos de exportación mezclados.
- **Propuesta:** simplificar `Archivo` (*Abrir…*, *Recientes ▸*, *Guardar*, *Guardar como…*, **Exportar… `Ctrl+E`**, *Capturar imagen…*, *Ajustes…*) y convertir **Exportar…** en una ventana visual con tarjetas grandes ilustradas para elegir formato (*Schematic `.schem`*, *Litematica `.litematic`*, *Litematic por partes*, *Piezas `.nbt`*, *Mundo jugable Anvil* y *Lista de materiales*).

### 14. Acciones en línea al vuelo en Materiales (cero saltos de lista)
- **Problema actual:** seleccionar un bloque en *Materiales* inserta una caja nueva arriba del buscador (`app.rs:2578`), empujando toda la lista hacia abajo y rompiendo el ritmo visual.
- **Propuesta:** mostrar botones compactos de icono integrados en la propia fila al pasar el cursor o seleccionarla (*Resaltar / Aislar*, *Reemplazar*, *Excluir* y clic derecho para *Copiar ID*), manteniendo el buscador y la lista completamente estables.

### 15. Fusión de selectores en un único Catálogo de Bloques con favoritos
- **Problema actual:** `Choose a block` (`app.rs:4824`) y `Replace` (`app.rs:2717`) son dos ventanas distintas, con estilos diferentes y categorías impresas con `Debug` (`Stone`, `Colored`, `Other`).
- **Propuesta:** unificar ambos en un solo **Catálogo de Bloques** con chips de familia traducidos e iconos, fila fija de **Recientes y Favoritos (★)**, búsqueda instantánea y selector visual limpio para propiedades de estado del bloque.

### 16. Barra superior estructurada en tres zonas con estado del proyecto
- **Problema actual:** la barra superior no indica qué archivo está abierto, si hay cambios sin guardar ni ofrece botones rápidos de Deshacer/Rehacer.
- **Propuesta:** dividir la barra superior en: **Izquierda** (logo, menús y botones `Deshacer` / `Rehacer` con tooltip del último cambio), **Centro** (píldora con nombre del proyecto, badge `GLB / PY / SCHEM` e indicador naranja `•` si hay cambios sin guardar) y **Derecha** (estado en vivo del Puente IA, captura rápida y botón **Exportar**).

---

## C. Dinamismo extremo, cámara viva e interactividad 3D (17–34)

### 17. Cámara con interpolación suave e inercia amortiguada
- **Problema actual:** `OrbitCamera` (`view/camera.rs`) aplica saltos instantáneos al pulsar `F` o al clicar coordenadas en *Diagnóstico*, y el zoom por pasos de rueda se siente brusco.
- **Propuesta:** interpolar `target`, `yaw`, `pitch` y `distance` mediante amortiguamiento exponencial independiente de los FPS (`~180 ms`), despertando el repintado únicamente mientras haya movimiento activo.

### 18. Modo Vuelo en Primera Persona (`WASD` + Ratón) para explorar interiores
- **Problema actual:** `OrbitCamera` solo gira alrededor de un pivote; meterse dentro de castillos, casas, túneles o estructuras huecas para editar habitaciones por dentro resulta muy incómodo.
- **Propuesta:** permitir mantener clic derecho + `WASD / E / Q` (o pulsar `V` para alternar **Modo Órbita ↔ Modo Vuelo Creativo**) con aceleración suave y ajuste de velocidad con la rueda del ratón, ideal para recorrer y retocar interiores a escala de jugador.

### 19. Gizmo 3D interactivo de orientación cardinal y cambio Perspectiva / Ortográfica
- **Problema actual:** no se ven los ejes `X/Y/Z` ni puntos cardinales `N/S/E/O` de Minecraft en el visor, y las vistas Planta/Lateral solo existen al exportar una foto.
- **Propuesta:** añadir en la esquina superior derecha del visor un **Cubo/Gizmo 3D interactivo**: clicar `N`, `S`, `E`, `O`, `Arriba` o `Iso` rota suavemente la cámara a esa vista, arrastrar el gizmo orbita con rapidez y un botón central conmuta entre **Perspectiva** y **Vista Ortográfica** (perfecta para editar fachadas y planos sin distorsión).

### 20. Previsualización volumétrica 3D real del pincel y radio al vuelo (`Alt + Rueda`)
- **Problema actual:** `outline_cells` (`tools.rs:190`) dibuja siempre `1×1×1` aunque el radio del pincel sea `5` (`11×11×11`) o esfera.
- **Propuesta:** renderizar en 3D la silueta y los bloques fantasma semitransparentes de **todo el volumen real del pincel** (cubo o esfera, más sus copias de simetría `X/Y/Z`), y permitir agrandar o encoger el radio dinámicamente con `Alt + Rueda del ratón` o `[` / `]` mostrando el indicador de tamaño junto al cursor.

### 21. Trazo continuo al arrastrar con Colocar, Pintar y Borrar
- **Problema actual:** arrastrar con clic izquierdo en el visor siempre orbita la cámara (`app.rs:4679`), obligando a clicar bloque por bloque para pintar una pared.
- **Propuesta:** cuando `Colocar`, `Pintar` o `Borrar` estén activos, arrastrar con clic izquierdo aplica un **trazo fluido continuo** por donde pase el rayo 3D (con bloqueo opcional a un plano manteniendo `Ctrl`) y agrupa todo el trazo en **un solo `Deshacer`** al soltar; orbitar sigue disponible en todo momento con clic derecho/central o `Espacio + Arrastrar`.

### 22. Herramientas rápidas de Línea elástica, Muro y Bote de pintura 3D (*Flood Fill*)
- **Problema actual:** rellenar una fachada irregular o trazar una fila diagonal requiere decenas de clics o crear cajas rectangulares.
- **Propuesta:**
  - **Modo Línea (`Shift + Clic`):** muestra una línea o muro fantasma elástico desde el último bloque colocado hasta el cursor con contador de longitud antes de confirmar.
  - **Bote de pintura 3D:** reemplaza superficies conectadas del mismo bloque (limitado opcionalmente a una cara plana o radio máximo) con una animación breve de onda de color desde el punto clicado.

### 23. Fantasma 3D en vivo para Estampar plantillas, Formas y Caminos
- **Problema actual:** *Pegar* solo marca 1 celda vacía; *Forma…* solo dibuja la caja AABB exterior; *Camino* muestra cubos sueltos sin unión.
- **Propuesta:** dibujar una malla fantasma translúcida en tiempo real sobre el mundo: la estructura completa ya rotada/espejada siguiendo al cursor antes de estamparla (con tecla `R` para rotarla `90°` en vivo sin ir a la ventana), la forma real voxelizada (esfera, cúpula, techo con escaleras, arco) al mover deslizadores, y el trazado continuo del camino sobre el terreno.

### 24. Nodos 3D arrastrables en el visor para Curvas (*Barrido*) y *Caminos*
- **Problema actual:** en `ShapeKind::Sweep` (`app.rs:3598`) los puntos de la curva se editan a ciegas con cajas numéricas `X/Y/Z`, y en `Camino` no puedes mover un punto intermedio equivocado sin borrar todos (`Borrar puntos`).
- **Propuesta:** representar cada nodo en el visor 3D como una **esfera interactiva numerada (`1 → 2 → 3`)** que se puede arrastrar sobre el terreno o en los 3 ejes, clic en mitad del tramo para insertar un nuevo punto y clic derecho en un nodo para eliminarlo, recalculando la curva en directo.

### 25. Selección elástica en vivo y manipuladores 3D (Estirar, Mover, Rotar y Clonar)
- **Problema actual:** entre el primer y segundo clic de `Seleccionar`, la caja no acompaña al ratón, y una vez creada no se puede mover ni redimensionar desde el visor.
- **Propuesta:**
  - Mostrar la caja elástica y sus medidas `X × Y × Z (N celdas)` en tiempo real mientras mueves el cursor hacia la segunda esquina.
  - Añadir **tiradores en las 6 caras** para estirar/encoger la caja arrastrando en 3D, más un modo **Transformar selección** con flechas para desplazar, rotar `90°`, espejar o `Alt + Arrastrar` para clonar la estructura seleccionada en vivo.

### 26. Vínculo dinámico bidireccional (*Live Hover Link*) y modo Rayos X (*Solo*)
- **Problema actual:** `Highlight` mezcla el color del bloque al 50 % con naranja (`view/render.rs:396`), pero si el bloque está oculto en el interior no se ve, y hay que clicar 3 pasos para activarlo.
- **Propuesta:**
  - **Hover instantáneo:** solo con pasar el ratón por una fila de *Materiales*, esos bloques se iluminan suavemente en el visor 3D; pasar por un aviso de *Diagnóstico* lanza un aro pulsante en su posición 3D.
  - **Modo Aislar / Rayos X:** al pulsar el icono de ojo en un material (o mantener `Alt` al pasar sobre él), el resto de la construcción se atenúa en GPU a una silueta translúcida al `12 %` de opacidad, dejando flotando nítidamente todos los bloques de ese material aunque estén enterrados.

### 27. Menú radial rápido bajo el cursor (*Pie Menu* con `Q`)
- **Problema actual:** cambiar entre herramientas, vistas o últimos bloques obliga a cruzar toda la pantalla hasta las barras laterales.
- **Propuesta:** al mantener pulsada `Q`, desplegar alrededor del cursor un **menú radial animado** con las herramientas de edición, un anillo secundario con los 6 últimos bloques usados y acciones rápidas (*Rellenar*, *Vaciar*, *Encuadrar*); mover el ratón unos píxeles y soltar `Q` ejecuta la elección instantáneamente.

### 28. Edición directa contextual sobre bloques (`Clic derecho` / `Tecla R`)
- **Problema actual:** para editar un cartel, cofre, barril o estandarte hay que activar `Select`, clicar 2 veces el mismo bloque e ir al menú `Herramientas → Cartel…` (`app.rs:1978`); tampoco hay tecla rápida para girar una escalera o tronco mal orientado.
- **Propuesta:**
  - Apuntar a cualquier bloque con estados (`facing`, `axis`, `half`, `shape`) y pulsar **`R`** cicla su orientación al instante en el visor.
  - Hacer **`Alt + Clic` o doble clic** sobre un cartel, cofre, barril o estandarte abre una **tarjeta popover anclada junto al bloque** para editarlo en el acto sin tocar menús.

### 29. Mapa de alturas interactivo en vivo dentro de *Terreno…* y *Clima…*
- **Problema actual:** ajustar ruido Perlin (`Escala`, `Octavas`, `Semilla`, `Nivel de agua`) en `terrain_window` es un proceso de prueba y error a ciegas pulsando *Aplicar* y *Deshacer*.
- **Propuesta:** integrar en la ventana *Terreno…* un **lienzo interactivo `160×160 px` en vivo** que pinte al instante el mapa topográfico con curvas de nivel y colores de agua/costa/cumbre al mover cualquier deslizador o arrastrar el mapa para desplazar el origen `(X, Z)`, junto a un botón `🎲 Semilla aleatoria` y opción de vista previa 3D en directo.

### 30. Plano de corte en vivo en 3D (*Live Cutaway*) y modo «Guía capa por capa»
- **Problema actual:** revisar interiores huecos o construir el modelo en Minecraft supervivencia capa a capa solo cuenta con un volcado de texto ASCII estático en *Inspeccionar*.
- **Propuesta:**
  - Añadir a un costado del visor una **barra deslizante vertical de altura (`Y`)** con doble tope (`Y mín` / `Y máx`) enviada por uniforme al shader (`if world_y > u.cut_y { discard; }`) para rebanar el edificio en 3D a 60+ FPS sin remallar nada.
  - Incluir un **Modo Guía de Construcción**: muestra la capa `Y` actual al 100 % de brillo, las capas inferiores ligeramente atenuadas como referencia y botones `▲ Subir capa` / `▼ Bajar capa` (`RePág` / `AvPág`) con el conteo de materiales exacto de ese piso.

### 31. Visor 2D interactivo tipo *Blueprint* en la pestaña Inspección
- **Problema actual:** `Inspect → Slice` (`panels/inspect.rs`) dibuja letras ASCII monoespaciadas y falla cuando la planta es grande.
- **Propuesta:** renderizar un **plano 2D interactivo a todo color** con las texturas reales de la capa elegida, zoom y paneo suaves con el ratón, rejilla de coordenadas cada `16` bloques (chunks), resaltado del bloque al pasar el cursor y clic para saltar la cámara 3D a ese punto (manteniendo un botón *Copiar ASCII* para compartir con agentes).

### 32. Coreografía visual en vivo para Scripts Python y Agentes IA (MCP)
- **Problema actual:** cuando un agente MCP o un script modifica secciones en segundo plano (`poll_live`, `poll_script`), los bloques cambian de golpe sin pista visual de dónde ocurrió el cambio.
- **Propuesta:** aplicar un **destello cálido decreciente (`300 ms`)** sobre las secciones recién actualizadas por script/IA, mostrar una píldora viva *"Agente construyendo · +1 240 bloques"* con interruptor **Seguir actividad con la cámara** y opción para resaltar con un borde sutil las *ediciones manuales del usuario* encima del mundo base del script.

### 33. Tira visual e interactiva del Historial (*Undo Timeline*)
- **Problema actual:** Deshacer/Rehacer funciona a ciegas sin lista de pasos.
- **Propuesta:** al clicar una flecha junto a `Deshacer`, abrir una lista cronológica con icono, nombre limpio y recuento de celdas (*«Pintar piedra (34)»*, *«Techo a dos aguas (180)»*, *«Erosionar terreno»*): pasar el cursor previsualiza hasta qué paso volverías y un clic revierte varios pasos de una vez.

### 34. Modo Presentación *Turntable* (Plataforma giratoria)
- **Problema actual:** no hay forma automática de exhibir o grabar en vídeo una construcción girando suavemente.
- **Propuesta:** añadir un botón/atajo **Girar maqueta (`T`)** con control de velocidad y ángulo que rote suavemente la cámara alrededor de la pieza (ocultando opcionalmente toda la UI flotante con transición *fade-out* hasta mover el ratón).

---

## D. Estética visual, iluminación GPU y acabado moderno (35–48)

### 35. Bloques emisivos con luz propia y resplandor (*Bloom*) en `wgpu`
- **Problema actual:** `SHADER` (`view/render.rs:394`) oscurece por igual piedra y lava (`texel.rgb * in.shade`), haciendo que lava, glowstone, faroles, linternas marinas, antorchas, magma, amatista o textos brillantes de carteles pierdan toda su magia.
- **Propuesta:** añadir un bit/atributo emisivo en los vértices de bloques luminosos para que ignoren el oscurecimiento de cara inferior/lateral, junto con un pase ligero de **Bloom suave** opcional que proyecte un halo cálido alrededor de fuentes de luz.

### 36. Oclusión ambiental (*Ambient Occlusion*) suave por vértice y sombras direccionales
- **Problema actual:** `SHADE` aplica un único valor plano por cara (`1.0` arriba, `0.8` en X, `0.6` en Z); una escalera interior o rincón profundo tiene exactamente el mismo brillo que un bloque expuesto al cielo, aplanando el volumen.
- **Propuesta:** calcular **AO clásica de vóxeles en los 4 vértices de cada quad** durante el mallado (oscureciendo suavemente las aristas cóncavas donde se juntan 2 o 3 bloques vecinos, tal como hace Minecraft con *Smooth Lighting*), dando profundidad tridimensional inmediata a cualquier modelo casi sin coste por frame.

### 37. Agua y cristal mejorados con reflejo Fresnel y ondas sutiles
- **Problema actual:** los bloques translúcidos (`translucent_shader`, `view/render.rs:256`) se ven como láminas planas con alfa constante.
- **Propuesta:** añadir en el fragment shader translúcido un reflejo **Fresnel** suave del color del cielo según el ángulo de visión (`dot(normal, view_dir)`), brillo especular del sol sobre el agua y un desplazamiento sutil opcional en la superficie de agua/lava.

### 38. Preajustes de atmósfera e iluminación del visor 3D
- **Problema actual:** el fondo siempre es un único degradado vertical y la dirección de luz es fija.
- **Propuesta:** incorporar en la barra del visor un selector de **Ambiente visual** con transición suave:
  - **Estudio Cantera** (carbón cálido / crema de marca con luz equilibrada);
  - **Mediodía claro** (cielo celeste suave y sombras nítidas);
  - **Atardecer dorado** (luz rasante cálida que realza fachadas y relieves);
  - **Noche** (cielo azul profundo donde destacan ventanas, faroles y lava con *Bloom*);
  - **Modo Maqueta / Arcilla (*Clay*)** (renderiza todos los bloques en blanco mate cálido con AO pura para evaluar proporciones arquitectónicas sin distracción de texturas).

### 39. Contornos 3D con test de profundidad, líneas ocultas punteadas y estilo CAD
- **Problema actual:** `paint_box_outline` (`app.rs:5301`) traza líneas 2D sólidas encima de toda la imagen: una selección detrás de un muro se ve como si estuviera delante, y muchas marcas de revisión saturan el visor.
- **Propuesta:** mover el renderizado de cajas/selecciones a un pase `wgpu` con lectura del *depth buffer*: **trazo nítido con velo translúcido al `8 %` en caras visibles y línea discontinua tenue al `25 %` detrás de geometría**, rematando las 8 esquinas con escuadras luminosas (*corner brackets*) limpias.

### 40. Rejilla de suelo infinita atenuada por distancia y cotas 3D de dimensiones
- **Problema actual:** el modelo flota en el vacío sin referencia del nivel `Y = 0` ni de los límites de chunks (`16×16`).
- **Propuesta:** dibujar en un quad de suelo mediante shader procedural una **rejilla infinita con *fade-out* suave hacia el horizonte**, líneas finas cada bloque y líneas destacadas cada `16` bloques (chunks), complementada por **reglas/cotas 3D exteriores** opcionales que indiquen las medidas totales `Ancho × Alto × Largo` de la construcción.

### 41. Tarjetas flotantes con efecto cristal esmerilado, bordes biselados y sombras suaves
- **Problema actual:** las tarjetas flotantes (`ui_kit::floating`) son bloques opacos con borde plano de `1 px`.
- **Propuesta:** dotar a las tarjetas sobre el visor de ligera translucidez configurable (`88 % – 96 %`), un bisel interior luminoso superior (`1 px` blanco al `8 %`), sombra difusa amplia (`blur: 18, offset: [0, 6]`) y animación sutil de entrada (*fade + scale* del `96 %` al `100 %`).

### 42. Sistema de superficies con 4 niveles de elevación cromática
- **Problema actual:** toda la app usa el mismo `pal.panel` plano.
- **Propuesta:** enriquecer `Palette` en `theme.rs` (conservando validación WCAG automática) con `bg_sunken` (campos, pozos de scroll y barra de estado), `panel_base` (paneles laterales), `card_elevated` (tarjetas, cabeceras activas y popovers) y `accent_soft` (fondos tintados suaves para chips y selecciones).

### 43. Galería de temas visuales y selector de color de acento
- **Problema actual:** solo hay modo *Oscuro carbón* y *Claro crema* con naranja fijo.
- **Propuesta:** añadir temas **Pizarra fría (Slate)**, **Negro OLED** y **Arena clara**, más elección de color de acento (**Terracota Cantera**, **Esmeralda**, **Ámbar**, **Azul Cobalto**, **Coral**) que recalcule automáticamente tintes de selección, barras de progreso y resaltados 3D.

### 44. Pantalla de bienvenida rica con Proyectos recientes ilustrados
- **Problema actual:** la pantalla inicial sin archivo cargado está casi vacía (`app.rs:3235`).
- **Propuesta:** presentar una portada moderna con **4 tarjetas de inicio rápido** (*Convertir modelo 3D*, *Abrir Schematic*, *Generar terreno*, *Consola Python*) y una galería de **Proyectos recientes** con miniatura renderizada automáticamente al guardar, dimensiones, conteo de bloques y etiqueta de fecha.

### 45. Miniaturas isométricas 3D reales en Materiales y muestra activa
- **Problema actual:** `paint_swatch` (`app.rs:2839`) solo recorta la cara superior 2D del bloque (`uvs[2]`), haciendo irreconocibles escaleras, antorchas, vallas, puertas, flores o cofres.
- **Propuesta:** mostrar las **miniaturas isométricas 3D reales** de `Thumbs` en cada fila de *Materiales*, en los toasts y en el botón de bloque activo de la barra flotante (con aumento al `200 %` en un tooltip limpio al pasar el ratón).

### 46. Widget visual `BlockField` en lugar de escribir IDs en texto plano
- **Problema actual:** *Conversión*, *Forma…*, *Terreno…*, *Camino* y *Contenedores* usan `TextEdit::singleline` crudos donde hay que saber escribir IDs exactos en inglés.
- **Propuesta:** reemplazarlos por **`BlockField`**: un selector compacto con miniatura 3D + nombre traducido + autocompletado desplegable con iconos mientras escribes + botón de catálogo visual + botón cuentagotas 3D.

### 47. Tarjetas visuales para Paletas de conversión y Controles deslizantes modernos (*Scrubby Sliders*)
- **Problema actual:** elegir paleta en *Conversión* es un desplegable de palabras sueltas (`all`, `survival`, `stone`) y los parámetros numéricos son pequeños `DragValue` sin contexto visual.
- **Propuesta:**
  - Mostrar junto a cada **Paleta predefinida** una muestra de **6 miniaturas representativas** de los bloques que contiene.
  - Sustituir `DragValue` principales por **barras deslizantes rellenas estilo Blender** (*scrubby sliders*: arrastras en cualquier punto o haces clic para teclear) acompañadas de chips rápidos (`32` · `64` · `128` · `256` · `512`) en el tamaño del modelo.

### 48. Editores visuales diegéticos para Carteles (WYSIWYG) y Cofres (`9×3`)
- **Problema actual:** el editor de carteles (`app.rs:3717`) son 4 cajas de texto grises y el de cofres/barriles es una tabla de números `Slot 0..26`.
- **Propuesta:**
  - **Carteles:** escribir directamente sobre un lienzo con la **textura real de la madera del cartel**, aplicando en vivo el color del tinte y un resplandor exterior cuando se marca *Texto brillante*.
  - **Cofres y Barriles:** cuadrícula visual de **27 casillas (`9×3`)** con iconos de objetos, contadores apilados y soporte para arrastrar y soltar objetos entre ranuras.

---

## E. Micro-interacciones, tactilidad y flujo profesional (49–58)

### 49. Micro-animaciones fluidas en paneles, listas y estados
- **Problema actual:** todos los cambios de estado en widgets ocurren en un único frame sin transición.
- **Propuesta:** animar con curvas suaves (`120–180 ms`) el despliegue de secciones colapsables, el desplazamiento del indicador de pestaña activa, el crecimiento de las barras de porcentaje en *Materiales*, el realce de tarjetas al pasar el ratón y un indicador pulsante suave mientras corre un trabajo en segundo plano.

### 50. Sistema de notificaciones *Toast* apilables y accionables
- **Problema actual:** los avisos de éxito se pierden como texto gris estático en la barra de estado y los errores bloquean la parte inferior central hasta cerrarlos a mano.
- **Propuesta:** mostrar *Toasts* elegantes en la esquina inferior derecha con deslizamiento suave, icono semántico, barra temporal de auto-cierre (`4 s`, pausada en hover) y botones directos (*«Abrir imagen»*, *«Ver en carpeta»*, *«Deshacer cambio»*).

### 51. *Drag & Drop* reactivo a pantalla completa con detección inteligente
- **Problema actual:** arrastrar un archivo sobre la ventana no muestra ninguna respuesta visual hasta soltarlo.
- **Propuesta:** iluminar el visor con un marco punteado animado al detectar `hovered_files`, mostrando el icono según la extensión (`.glb`, `.schem`, `.py`, `.cantera`) y zonas de soltado contextuales (*«Soltar a la izquierda para abrir proyecto»* vs *«Soltar a la derecha para cargar como plantilla de estampado»* cuando hay un mundo abierto).

### 52. Cortina comparadora interactiva «Modelo 3D Original vs. Bloques» (*Before / After Split*)
- **Problema actual:** `Mostrar modelo original` es un simple checkbox oculto en el menú `Ver` que superpone una malla azul fija al `40 %` (`OVERLAY_SHADER`, `view/render.rs:335`).
- **Propuesta:** añadir en el visor un modo **Comparación interactiva** con dos variantes: **Deslizador de opacidad** (`0 % – 100 %` con texturas originales del GLTF si existen) y **Cortina divisoria vertical arrastrable** que muestra a la izquierda el modelo 3D original y a la derecha la construcción en bloques sincronizados con la misma cámara.

### 53. HUD flotante de inspección bajo el cursor
- **Problema actual:** no puedes ver coordenadas `(X, Y, Z)` ni qué bloque y estado exacto hay bajo el ratón sin cambiar de herramienta.
- **Propuesta:** mostrar una cápsula minimalista en la esquina inferior del visor con la **miniatura 3D, nombre legible, propiedades de orientación y coordenadas `(X, Y, Z)`** de la celda apuntada en tiempo real (ocultándose suavemente cuando el cursor sale del modelo).

### 54. Paleta de comandos universal (`Ctrl+K`)
- **Problema actual:** acciones como *Conectar bloques*, *Clima y desgaste*, *Compactar memoria* o *Exportar por partes* requieren buscar en varios menús.
- **Propuesta:** abrir con `Ctrl+K` un buscador flotante instantáneo con coincidencia difusa para ejecutar cualquier herramienta, abrir paneles, cambiar tema/escala, saltar a una coordenada `(x, y, z)` o elegir un bloque del catálogo sin soltar el teclado.

### 55. Modo Supervivencia en Materiales (Stacks, Shulkers, familias y checklist)
- **Problema actual:** la lista solo enseña enteros totales (`3 500`) sin organización por tipo de material ni unidades del juego.
- **Propuesta:** permitir alternar cantidades entre **Bloques**, **Stacks (`×64`)** y **Cajas Shulker (`×1 728`)**, agrupar la lista en secciones colapsables por familia (*Piedra*, *Madera*, *Cobre*, *Decoración*) e incluir **casillas de progreso (*Checklist*)** con barra de completado total de la obra.

### 56. Estudio fotográfico en *Capturar imagen…* con previsualización en vivo
- **Problema actual:** `render_window` (`app.rs:2194`) es un formulario ciego de números `Tamaño X × Y` que solo enseña el resultado tras guardar el PNG en disco.
- **Propuesta:** incluir una **miniatura de encuadre en vivo** dentro del diálogo, proporciones rápidas (`16:9`, `1:1`, `9:16`, `4K`), casilla de **Fondo transparente PNG**, selector de iluminación/hora del día y botón **Copiar imagen al portapapeles** con un solo clic para pegarla directo en Discord o redes.

### 57. Cursores contextuales dinámicos y atajos visuales integrados
- **Problema actual:** el cursor del ratón es siempre la flecha estándar sobre el visor, sea cual sea la herramienta activa, y muchos atajos (`1–7`, `Esc`, `F`, `Enter`) pasan desapercibidos.
- **Propuesta:** cambiar dinámicamente el cursor según la acción (mano al orbitar/panear, mira de precisión al colocar/pintar, cuentagotas al muestrear, flechas dobles sobre tiradores 3D) y mostrar pequeños distintivos (`1`..`7`, `F`) discretos en una esquina de los botones de herramienta (ocultables en Ajustes).

### 58. Tipografía con cifras tabulares y pulido de micro-detalles visuales
- **Problema actual:** cuando cambian los números de bloques, progreso o segundos de ejecución, el texto proporcional cambia de ancho y produce micro-vibraciones horizontales en las barras.
- **Propuesta:** usar **cifras tabulares (`tabular figures`)** en todos los contadores numéricos, coordenadas y porcentajes; añadir iconos Phosphor temáticos en los títulos de sección colapsable, barras de desplazamiento finas auto-ocultables y estados vacíos ilustrados en todas las pestañas (*Diagnóstico*, *Inspección*, *Materiales*).

---

## Mapa visual de la arquitectura UI propuesta

```mermaid
flowchart TB
    subgraph Top["Barra Superior (3 zonas limpias)"]
        T1["Logo + Menús + Undo/Redo con historial"]
        T2["Chip central: Proyecto activo · Tipo · Estado guardado"]
        T3["Estado Puente IA + Captura rápida + Botón Exportar (Hub)"]
    end

    subgraph Main["Área Principal Personalizable (Escala 80%–150% + Modo Zen)"]
        L["Panel Izquierdo Plegable (Contextual)\n• Malla 3D: Tamaño, Paletas visuales, Relleno\n• Script .py: Controles en vivo y parámetros\n• Schematic: Región y versión"]
        V["Visor 3D Dinámico (wgpu)\n• Cámara suave + Modo Vuelo WASD + Gizmo N/S/E/O\n• AO por vértice + Bloques emisivos/Bloom + Fresnel\n• Pincel volumétrico 3D + Fantasmas de Forma/Plantilla\n• Rayos X al pasar por Materiales + Corte Y en vivo\n• Cortina Antes/Después + Rejilla infinita de chunks"]
        R["Panel Derecho Plegable (Materiales)\n• Miniaturas isométricas 3D + Zoom S/M/L/XL\n• Vista Lista / Cuadrícula + Agrupación por familia\n• Acciones inline sin saltos + Modo Stacks/Shulkers"]
    end

    subgraph Overlays["Capas Flotantes Acrílicas y Micro-interacciones"]
        O1["Barra de herramientas acoplable (28/36/44 px) + Pie Menu (Q)"]
        O2["Píldora compacta de 1 renglón + HUD de bloque/coords bajo cursor"]
        O3["Paleta de comandos (Ctrl+K) + Toasts animados con acción"]
    end

    subgraph Bottom["Panel Inferior Redimensionable"]
        B1["Diagnóstico unificado · Blueprint 2D interactivo · Registro · Consola acoplable"]
    end

    Top --> Main
    Main --> Bottom
    Overlays -.-> V
```

---

## Hoja de ruta recomendada por fases (Impacto vs. Esfuerzo)

| Fase | Propuestas incluidas | Qué cambia de inmediato | Esfuerzo |
|---|---|---|---|
| **1. Base limpia, nombres e interfaz adaptable** | **#1–#3, #5, #9–#12, #16, #58** | Cero spanglish, nombres legibles de bloques, escala global `80–150 %`, paneles plegables con modo Zen, ventanas redimensionables y panel izquierdo inteligente según abras `.glb` o `.py`. | Bajo – Medio |
| **2. Componentes visuales y acabado estético UI** | **#4, #6–#8, #13–#15, #41–#48, #55** | Superficies con profundidad y efecto cristal, temas/acentos nuevos, miniaturas 3D reales en Materiales, widget `BlockField`, catálogo unificado con favoritos, carteles WYSIWYG, cofres `9×3` y pantalla de inicio con recientes. | Medio |
| **3. Visor 3D espectacular (Shaders e Iluminación)** | **#35–#40, #52, #56** | AO suave en vóxeles, bloques emisivos con *Bloom*, agua con Fresnel, 5 ambientes de iluminación (incl. Noche y Maqueta), rejilla infinita de chunks, contornos 3D con profundidad, cortina Antes/Después y estudio fotográfico. | Medio |
| **4. Dinamismo total e interacción 3D avanzada** | **#17–#34, #49–#51, #53–#54, #57** | Cámara suave + Vuelo `WASD`, Gizmo 3D, pincel volumétrico real (`Alt+Rueda`), pintura por arrastre y bote de pintura, fantasmas 3D de formas/plantillas, nodos arrastrables, Rayos X en hover, corte `Y` en vivo, *Pie Menu* (`Q`), `Ctrl+K` y *Toasts*. | Medio – Alto |

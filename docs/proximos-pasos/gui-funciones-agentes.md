# Funciones de los agentes en la GUI: lo hecho y lo que falta

Estado a 2026-12-13. Plan: `docs/superpowers/plans/2026-12-13-gui-funciones-agentes.md`.
Los commits están en `main` y no se han enviado con push. El cierre de la validación manual queda a cargo de ian.

## Pendiente para cerrar

1. **Prueba manual por ian:** ejecutar la GUI actualizada y completar la lista de la sección 5, incluida la edición de entidades existentes y las mezclas de terreno. Anotar cualquier fallo y corregirlo antes de dar el plan por cerrado.
2. **Revisión independiente:** el plan pedía una revisión de toda la rama desde `3d8eef5` con el modelo más capaz. Se hizo una revisión durante la implementación, pero no hay evidencia de una revisión independiente completa con otro modelo. Falta realizarla y resolver sus hallazgos.
3. **Limitaciones que permanecen:** los datos NBT que el editor no puede representar con seguridad se rechazan; `user_edits` comunica la posición y el bloque, no el contenido NBT. Los trabajos de terreno, caminos y pegado comparten un carril. La lista completa está en la sección 6.
4. **Comprobaciones opcionales pendientes:** los tests `big_world` y el benchmark de latencia están marcados como ignorados; las pruebas normales no los ejecutan.

Los cambios están en commits locales, sin push. El archivo `docs/proximos-pasos/pendientes-y-mejoras.md` tenía modificaciones previas ajenas a este trabajo y se ha dejado intacto.

## Resumen

| Tarea | Qué añade | Commit | Estado |
|---|---|---|---|
| T1 | `world_ops`: cualquier operación de `World` se vuelve un `WorldEdit` deshacible | `8aa40fb` | Hecha |
| T2 | Panel *Revisar* (check) con opciones y marcas en el visor | `df16b8b` | Hecha |
| T3 | Panel *Inspeccionar*: `describe` y `slice_text` | `4955ffd` | Hecha |
| T4 | *Guardar imagen…* (render a PNG) | `489a729` | Hecha |
| T5 | Menú *Herramientas*: conectar, envejecer (weather) y estadísticas | `29d613e` | Hecha |
| T6 | Formas desde la selección y editor de patrón (`mix`) | `98aa1ab` | Hecha |
| T9 | Panel *Agente*: guía, estado del enlace, ediciones a mano y consola de Python | `df8ef9a` | Hecha |
| — | Arreglo: el agente cuenta como conectado antes de que se responda a su saludo | `1b388bb` | Hecha |
| T7 | Terreno: generar, suavizar, erosionar, capa superior y agua | `a10a8ff` | Hecha |
| T8 | Caminos (A*), pegar plantillas y dispersar copias | `e040c45` | Hecha |
| T10 | Entidades de bloque: cartel, cofre, barril y estandarte | `a79b158` | Implementada; pendiente de validación manual |
| T11 | Documentación (README, CHANGELOG, AGENTS.md) y cierre | — | Hecha; falta la validación manual |
| Final | Revisión y validación | — | Pruebas automáticas terminadas; falta validación manual |

Comprobaciones tras T8:
- `cargo fmt --all --check` y `cargo clippy --workspace --all-targets -- -D warnings` pasan sin avisos.
- `cargo test --workspace` da 23 bloques `test result: ok` y 0 fallos.

## Lo hecho, tarea por tarea

### T1 — `world_ops` (`crates/cantera-gui/src/world_ops.rs`)

- `op_edit(world, |w| ...)` ejecuta una operación de `World` sobre una copia y devuelve el `WorldEdit` con las diferencias.
  - Las diferencias se calculan solo en las secciones que cambiaron, con `World::changed_sections`, nuevo en `cantera-world`.
- `tool_region(selection, world)` devuelve la región por defecto: la selección si existe, si no todo el build.
- Así, todas las herramientas nuevas pasan por `apply_edit`. Esto les da deshacer y rehacer, remesh y la publicación al enlace en vivo.

### T2 — Panel *Revisar* (`panels/check.rs`)

- Revisa cualquier proyecto, no solo los scripts.
- Opciones:
  - flotantes;
  - jugabilidad (`gameplay`);
  - límite de avisos;
  - región.
- Corre en segundo plano (`Job::Check`) y descarta los resultados viejos.
- Marca los problemas en el visor 3D, con un color por tipo (`theme::issue_color`).
- El panel inferior de scripts pasó a ser un panel inferior general con la pestaña "Revisar".

### T3 — Panel *Inspeccionar* (`panels/inspect.rs`)

- `describe` del build.
- Cortes de texto (`slice_text`) por eje y capa.
- Los errores de capa se muestran en color de aviso.

### T4 — *Guardar imagen…* (`panels/render_dialog.rs`)

- Vistas:
  - iso;
  - arriba;
  - lado;
  - corte;
  - la vista actual de la cámara.
- Opciones: rejilla, tamaño y región.
- Corre en su propio carril (`Job::Render`), así que no frena ni cancela una exportación.
- Una capa fuera del build se rechaza con un mensaje claro.
- Nueva línea `status_note` en la barra de estado, por ejemplo "Imagen guardada: ruta".

### T5 — Menú *Herramientas* (`panels/world_tools.rs`)

- *Conectar*: une vallas, paneles y muros con sus vecinos.
- *Envejecer* (weather), con nieve, musgo, desgaste y semilla. Valores por defecto: 80, 3, 0.1 y 0.
- *Estadísticas*: bloques y huella (fingerprint).
- Todo se deshace con un solo Ctrl+Z.

### T6 — Formas y patrones (`panels/shapes.rs`, `panels/pattern.rs`)

- Formas desde la selección:
  - caja (llena o hueca);
  - esfera;
  - cilindro (con eje);
  - cúpula;
  - toro;
  - tejado (tipos, escaleras, losa y extremos);
  - arco (altura y grosor).
- Las formas redondas se recortan a la caja de la selección.
- Editor de patrón `mix`: varios bloques con peso.
- Un bloque que no existe da un error con el nombre más parecido y no se aplica nada.

### T9 — Panel *Agente* (`panels/agent.rs`)

- Se abre desde *Herramientas → Agente…* o haciendo clic en el indicador del enlace en la barra de estado.
- Muestra:
  - el estado del enlace en vivo;
  - la configuración MCP;
  - la guía;
  - las ediciones a mano que se le reportarán al agente (`user_edits`).
- Consola de Python:
  - escribe `~/.cantera/console/console.py` y lo ejecuta con el mismo motor que los scripts;
  - *Reiniciar* borra las ediciones a mano de la consola.

### Arreglo `1b388bb` — conexión del agente

- El servidor en vivo respondía al saludo antes de contar al cliente, así que a veces el agente no salía como conectado. El test fallaba 4 de cada 5 veces.
- Ahora primero cuenta y luego responde. El test pasa 8 de 8 veces.

### T7 — Terreno (`panels/terrain.rs`)

- Pestañas:
  - **Generar**: ruido Perlin, semilla, escala, octavas, altura base, amplitud, patrones de superficie, relleno y fondo (bloques individuales o mezclas con peso), y nivel de agua opcional.
  - **Suavizar**.
  - **Erosionar**.
  - **Capa superior**.
- El agua solo rellena el aire bajo el nivel; nunca sustituye el suelo.
- En el visor, el agua usa el primer fotograma de `water_still` del cliente de Minecraft o del paquete de recursos, con tinte azul y como cubo opaco y estático. Sin esa textura se usa un color plano. Esta representación no cambia los bloques exportados ni el render a PNG.
- Corre en segundo plano (`Job::Terrain`, carril 7).
- El resultado solo se aplica si el proyecto no cambió mientras corría. Si cambió, un aviso dice que no se aplicó.
- Si no hay build abierto, se crea un mundo vacío.

### T8 — Caminos, pegar y dispersar (`panels/road.rs`, `panels/paste.rs`)

**Herramienta *Path* (tecla 6)**
- Haz clic en puntos del suelo; quedan marcados en el visor.
- Enter, o el botón *Construir camino*, construye el camino.
- Hay dos modos:
  - **En línea recta.**
  - **Buscar ruta (A\*)**, con pendiente máxima, excavación máxima, losa en los escalones y puentes sobre el agua. Si no hay ruta, sale un error y no se construye nada.
- El primer Esc borra los puntos; el segundo vuelve a *Orbitar*.

**Herramienta *Paste* (tecla 7)**
- La plantilla se carga desde `.schem`, `.litematic` o `.nbt`, o se copia de la selección.
- Al hacer clic, se pega encima del bloque.
- Opciones:
  - rotar 0, 90, 180 o 270°, o al azar;
  - espejo X o Z;
  - modo Reemplazar, Sin aire o Solo en aire.

**Dispersar** (desde la misma ventana)
- Opciones: número de copias, separación mínima y semilla.
- Las copias van sobre la selección o sobre todo el build.
- La misma semilla da las mismas posiciones y los mismos giros.

Los caminos y el pegado corren en segundo plano, en el mismo carril que el terreno.

## Cierre y validación pendiente

### 1. T10 — Entidades de bloque (la tarea más grande)

- La capa de entidades participa en deshacer, rehacer, materialización, pegado y reemplazo de bloques.
- Los diálogos para una celda editan carteles, cofres, barriles y estandartes. El formato `.cantera` 3 y el formato 2 de las ediciones de scripts conservan NBT; se siguen leyendo proyectos 1 y 2 y ediciones 1.
- Al reabrir una entidad compatible, el diálogo carga sus campos y conserva orientación y datos adicionales; rechaza datos que no puede editar sin pérdida y evita sobrescribir cambios posteriores a su apertura.
- Los schematics abiertos y los deltas de scripts y del enlace en vivo conservan entidades. El intercambio nuevo necesita versiones actualizadas tanto de la GUI como de Python.
- Hay pruebas de ida y vuelta, exportación, deshacer, validación de carteles y transmisión por el proceso Python real.

### 2. T11 — Documentación y cierre

- Hecho: describir en `README.md` y `CHANGELOG.md` las herramientas de la GUI ya implementadas.
- Hecho: indicar en `crates/cantera-py/python/cantera/AGENTS.md` que la GUI ofrece herramientas del agente y que `user_edits` muestra las ediciones pendientes.
- Hecho: actualizar el inventario del plan y dejar explícita la validación manual pendiente.

### 3. Revisión final de toda la rama

- Revisión desde `3d8eef5`: se encontraron y corrigieron la pérdida de entidades al abrir schematics, la omisión de entidades en deltas de scripts y enlace, y la pérdida de NBT al cambiar el bloque propietario en una operación.
- También se descartan las comprobaciones que terminan después de que cambia el proyecto; los informes antiguos no dibujan marcas en el visor ni en imágenes.
- Se añadieron pruebas para esos recorridos. Pasaron `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, las pruebas del proceso Python real y las 349 pruebas de Python con la extensión optimizada.
- Queda la validación manual de la GUI por ian; el benchmark de latencia y `big_world` siguen ignorados por sus propias pruebas.

### 4. Funciones añadidas después de T1–T9

- `sweep`: puntos, radio, tipo de curva y separación en *Forma*.
- `compact`: compactación de memoria desde *Herramientas*.
- `paste_many`: posiciones explícitas, giros fijos, por posición o aleatorios, y espejos X, Z, XZ o aleatorios con la secuencia de Python.

### 5. Pruebas a mano pendientes (las hace ian)

No se pueden probar por código; falta abrir la GUI y comprobar:

- **Agente:**
  - el estado cambia a "conectado" al conectar un agente;
  - la consola ejecuta código;
  - *Reiniciar* limpia.
- **Terreno:**
  - la misma semilla da el mismo paisaje;
  - el agua no tapa el suelo;
  - con un cliente de Minecraft configurado, el agua muestra su textura azul estática; sin la textura, se ve un color plano;
  - suavizar, erosionar y capa superior actúan sobre la selección;
  - las mezclas con peso funcionan en las tres capas de generación;
  - cada operación se deshace con un Ctrl+Z.
- **Caminos:**
  - se ven los marcadores;
  - Enter construye;
  - A\* rodea un acantilado;
  - sin ruta sale un error en rojo;
  - Esc funciona en dos pasos.
- **Pegar:**
  - funcionan las plantillas `.schem`, `.litematic` y `.nbt`, y la copia de la selección;
  - una escalera girada 90° queda bien orientada;
  - el espejo y los tres modos funcionan.
- **Dispersar:**
  - la misma semilla repite el resultado;
  - el número de copias respeta el máximo.
- **Entidades:** crear y volver a editar un cartel, cofre, barril y estandarte; deshacer y rehacer; guardar y reabrir el proyecto, exportar y comprobar los datos en el juego. Abrir también un schematic con un cartel existente.
- **Barrido y pegado múltiple:** construir una curva, probar los tipos y deshacer; pegar una plantilla en varias posiciones con giros y espejos.
- **T2–T6** (de los puntos de control anteriores): revisar con marcas, inspeccionar, guardar imagen, herramientas y formas.

### 6. Limitaciones conocidas (decisiones tomadas, por si se quieren cambiar)

- **Ejecución:**
  - Conectar y envejecer corren en el hilo de la interfaz. En un build enorme, la ventana puede congelarse un momento.
  - Cargar una plantilla grande también ocurre en el hilo de la interfaz.
  - El terreno, los caminos y el pegado comparten un solo trabajo a la vez: mientras corre uno, los otros esperan.
- **Datos que no se actualizan solos:** las estadísticas se calculan al abrir la ventana y no se refrescan hasta volver a abrirla.
- **Consola de Python:**
  - Cada ejecución empieza con un mundo y variables nuevos. No conserva variables entre ejecuciones como el `build` de MCP.
  - Los números de línea de los errores salen desplazados en 1, por el preámbulo.
- **Formas y patrones:**
  - El tamaño de cúpula y toro sale de la selección, no de radios escritos a mano.
  - El tejado no usa el editor de patrón; tiene sus propios campos de escalera, losa y extremos.
- **Pegar:**
  - El punto de pegado es la celda pegada a la cara donde haces clic.
- **Enlace:** `user_edits` informa de la posición y el bloque de una entidad editada, pero no incluye su NBT. El protocolo actualizado envía una instantánea completa de entidades en cada delta.

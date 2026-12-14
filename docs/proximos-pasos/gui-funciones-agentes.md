# Funciones de los agentes en la GUI: lo hecho y lo que falta

Estado a 2026-12-13. Plan: `docs/superpowers/plans/2026-12-13-gui-funciones-agentes.md`.
Todo está en `main`, con un commit por tarea y sin push.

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
| T10 | Entidades de bloque: cartel, cofre, barril y estandarte | — | **Falta** |
| T11 | Documentación (README, CHANGELOG, AGENTS.md) y cierre | — | **Falta** |
| Final | Revisión de toda la rama | — | **Falta** |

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
  - **Generar**: ruido Perlin, semilla, escala, octavas, altura base, amplitud, bloques de superficie, relleno y fondo, y nivel de agua opcional.
  - **Suavizar**.
  - **Erosionar**.
  - **Capa superior**.
- El agua solo rellena el aire bajo el nivel; nunca sustituye el suelo.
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

## Lo que falta

### 1. T10 — Entidades de bloque (la tarea más grande)

- `EditedWorld` todavía no guarda entidades de bloque. Hay que hacer esto:
  - añadir una capa de entidades y `WorldChange::Entity { pos, before, after }`, incluida en `materialize`;
  - añadir `EditedWorld::plan_entity(pos, block, nbt)` para poner el bloque y su entidad en un solo edit;
  - guardar y cargar las entidades en `.cantera` con una versión de formato nueva, sin romper la lectura de `testdata/v1.cantera`;
  - crear las ventanas de la GUI con una selección de 1 celda:
    - *Cartel…*: 4 líneas, brillo y color;
    - *Cofre…* y *Barril…*: objeto, cantidad y ranura;
    - *Estandarte…*: color y patrones.
- Tests previstos:
  - `entity_edit_undo_removes_entity`;
  - `materialize_keeps_entities`;
  - `sign_line_too_long_is_error`;
  - `v1_project_still_opens`.

### 2. T11 — Documentación y cierre

- Añadir al `README.md` una sección con las herramientas nuevas de la GUI.
- Añadir las entradas al `CHANGELOG.md`.
- Añadir una línea a `crates/cantera-py/python/cantera/AGENTS.md`: lo que hace el agente también lo puede hacer la persona en la GUI, y `user_edits` se lo reporta.
- Marcar como hecha cada fila de la tabla de inventario del plan.

### 3. Revisión final de toda la rama

- Una revisión del código desde `3d8eef5` hasta el final, con el modelo más capaz.
- Después, una sola tanda de arreglos (cada uno con un test que falle primero) y la lista de detalles menores aplazados.

### 4. Funciones de agente que aún no tienen botón

Están en el inventario del plan pero no se hicieron en T1–T9:

| Función | Nota |
|---|---|
| `sweep` | Las formas de T6 no incluyen el barrido a lo largo de una curva. |
| `compact` | T5 añadió conectar, envejecer y estadísticas, pero no compactar. |
| `paste_many` igual al de Python | La GUI dispersa con su propio generador. La misma semilla da otros giros que en Python. |

### 5. Pruebas a mano pendientes (las hace ian)

No se pueden probar por código; falta abrir la GUI y comprobar:

- **Agente:**
  - el estado cambia a "conectado" al conectar un agente;
  - la consola ejecuta código;
  - *Reiniciar* limpia.
- **Terreno:**
  - la misma semilla da el mismo paisaje;
  - el agua no tapa el suelo;
  - suavizar, erosionar y capa superior actúan sobre la selección;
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
  - Los bloques del terreno son nombres sueltos, no mezclas `mix`.
- **Pegar:**
  - El espejo solo ofrece X y Z.
  - El punto de pegado es la celda pegada a la cara donde haces clic.

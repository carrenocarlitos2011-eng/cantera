# cantera-world y la API de Python: arquitectura y registro de decisiones

Complementa la hoja de ruta (`2026-12-11-cantera-python-roadmap.md`, que dice
*qué* se hace en cada fase) con *cómo está hecho* y *por qué*. Cubre las fases
1 a 6, todas completadas el 2026-12-11. Cada decisión lleva un número `W` para
poder citarla; las nuevas se añaden al final de la sección 3 y se hace commit
en el mismo cambio.

## 1. Mapa de crates

| Crate | Qué hace | Depende de |
|---|---|---|
| `cantera-core` | Conversión de modelos 3D a `BlockGrid` (importar, muestrear, paletas, escribir `.schem`/`.litematic`). Sin salida por terminal. | |
| `cantera-world` | Mundo disperso para construcciones enormes: secciones, patrones, formas, plantillas, terreno, ruido, `check`, `describe`, `fingerprint`, exportación en streaming. Sin Python ni GPU. | `cantera-core` (tabla de bloques) |
| `cantera-render` | Renderer sin ventana: mallado voraz, cámaras, rasterizador CPU, wgpu offscreen. Lo usa Python (`World.render`). | `cantera-world` |
| `cantera-py` | Paquete `cantera-mc` (`import cantera`): PyO3 0.30 `abi3-py39`, rust-numpy 0.30, construido con maturin. Más el código Python: `noise`, `layout`, `mcp`, `_worker`, `AGENTS.md`. | los tres anteriores |
| `cantera-cli` | Binario `cantera`: `convert`, `blocks`, `run` (ejecuta un script con el Python del usuario). | `cantera-core`, `cantera-world` |
| `cantera-gui` | App de escritorio (egui + wgpu): mallador propio con texturas, formas, fusión greedy, frustum culling, LOD y modo script con recarga en vivo. | `cantera-core`, `cantera-world` |

`cantera-py` no está en `default-members` para que `cargo build` funcione sin
Python; `cargo test --workspace` y `clippy --workspace` sí lo incluyen.

## 2. Cómo funciona por dentro

**Almacenamiento (`section.rs`, `world.rs`).** Un `World` es un mapa disperso de
secciones de 16³ celdas. Cada sección es uniforme (un solo bloque, O(1)) o
paletizada: paleta local más índices empaquetados en 1, 2, 4, 8 o 16 bits según
cuántos bloques distintos tenga. Lo que nunca se toca no existe, así que la
memoria crece con lo construido y no con la caja que lo contiene. Un mundo de
2000×2000 de terreno con 259 millones de bloques ocupa 29.5 MB y se genera en
0.74 s (medido con `w.stats()`).

**Registro de bloques (`block.rs`).** Cada bloque con su estado
(`minecraft:oak_stairs[facing=north]`) se internaliza una vez en un `BlockId`
(`u32`) global; 0 es aire. Los nombres se validan contra
`block_states.json` de `cantera-core`, con sugerencias del nombre más parecido.
Los ids son **locales al proceso**: dos procesos asignan ids distintos al mismo
bloque, por eso nada que dependa del orden de ids se guarda ni se compara (ver
W6 y W15).

**Edición masiva (`ops.rs`).** Todas las formas (`box`, `sphere`, `cylinder`,
`polygon`…) pasan por `update_sections`, que reparte las secciones afectadas
con rayon. Un `fill` que cubre una sección entera la deja uniforme sin escribir
celdas. Los patrones (`Block`, `Mix` con semilla) se evalúan por celda y son
deterministas.

**Plantillas (`template.rs`, `orient.rs`).** Una `Template` es un conjunto de
secciones con un ancla. Las secciones se comparten con `Arc` (copy-on-write):
pegar la misma plantilla 500 veces no duplica memoria hasta que se edita una
sección. `paste` rota y refleja con `Orient`, que también transforma el estado
de cada bloque (`facing`, `axis`, `rotation`, `shape` de escaleras, `hinge`…).

**Terreno (`terrain.rs`, `noise.rs`).** Los mapas de alturas y de biomas son
arreglos `[x][z]` en orden de filas (`i*nz + j`); los volúmenes densos son
`[x][y][z]` de `uint32`. El ruido (Perlin, simplex, Worley, fractal) se calcula
en Rust en paralelo y devuelve `float32`. `scatter` usa Poisson disk;
`erode`, `smooth`, `overlay` y `road` trabajan por columnas.

**Validación (`check.rs`).** Reglas por bloque a partir del nombre y del estado
(`rule_of`), ejecutadas por sección en paralelo; después una comprobación de
versión (`TooNew`) y la de estructuras flotantes. Esta última marca en un
bitset la capa del suelo y hace un relleno 26-conexo; lo no alcanzado se agrupa
y se reporta con su esquina más baja.

**Inspección (`inspect.rs`).** `describe` resume región, bloques principales y
capas por bandas de altura. `fingerprint` hashea nombres y posiciones.

**Render (`cantera-render`).** Mallado voraz por sección con versión por
sección (solo se vuelve a mallar lo modificado), vistas `iso`, `top`, `side`,
`slice` y cámara libre, rejilla opcional. wgpu offscreen cuando hay adaptador;
rasterizador CPU de respaldo.

**Puente Python (`cantera-py`).** Cada método pesado libera el GIL
(`py.detach`) y valida sus argumentos con errores que nombran la llamada y el
argumento (`World.fill(pattern): ...`). Los `.pyi` llevan docstring en cada
nombre público y un test (`test_stub_covers_every_public_name_with_a_docstring`)
lo exige.

## 3. Registro de decisiones

### Fases 1 a 3 (de la hoja de ruta, no repetidas aquí en detalle)

- **W1. Secciones de 16³ con paleta e índices en bits**, como Minecraft: es la
  única forma de que el espacio vacío no cueste y de que un `fill` enorme sea
  casi gratis.
- **W2. Exportación en streaming** desde las secciones a `.schem` y
  `.litematic`, sin armar el arreglo denso (objetivo: 100 M de bloques sin
  explotar la memoria).
- **W3. `cantera-world` no sabe de Python ni de GPU.** Así el motor se prueba y
  se mide solo (criterion) y la GUI puede usarlo después.
- **W4. wheels abi3** (un wheel por plataforma para Python ≥ 3.9). Consecuencia
  directa en W9: abi3 no ofrece el buffer protocol.
- **W5. Renderer sin ventana (`cantera-render`)** para Python, con
  rasterizador CPU de respaldo para máquinas sin GPU. *(Corregido en fase 7:
  `cantera-gui` mantiene su propio mallador con texturas y formas, ver W22.)*

### Fase 4: plantillas

- **W6. Los ids de bloque son locales al proceso.** Se aceptó (internar es lo
  que hace barato comparar y guardar) y se evita que se filtre: las
  plantillas guardadas usan nombres, no ids.
- **W7. Copy-on-write por sección con `Arc`**, no por plantilla: pegar 500
  veces la misma plantilla de 50 653 bloques mezclados, con rotación y espejo
  al azar, tarda 0.29 s y sube ~28 MB (objetivo < 2 s).
- **W8. La rotación transforma también el estado del bloque.** Se prueba con una
  referencia celda por celda en todos los modos y orientaciones.

### Fase 5: terreno y numpy

- **W9. `to_array` / `from_array` copian; no hay vistas sin copia.** La hoja de
  ruta pedía buffer protocol, pero las secciones están paletizadas (no existe un
  buffer `uint32` contiguo) y abi3 no lo ofrece. La copia es paralela y sin
  GIL; el cuello de botella real es el almacenamiento. numpy sigue siendo
  opcional: se importa al llamar, con un `ImportError` claro
  ("pip install numpy").
- **W10. Mapas `[x][z]` en orden de filas** y volúmenes `[x][y][z]`, iguales en
  Rust y en numpy, para que un mapa de alturas se pueda recortar con rebanadas
  directas (`h[x0:x1, z0:z1]`).
- **W11. `scatter` garantiza la separación entre bloques**, no entre centros
  reales: se muestrea con un margen de √2 porque las posiciones se redondean a
  enteros y sin margen la distancia entre bloques podía quedar por debajo de la
  pedida. Un test de Rust comprueba una separación de al menos 5 bloques.
- **W12. Ruido en Rust**, `float32` y en paralelo: no depender de librerías
  externas lentas ni de que numpy esté instalado.
- **W13. Aceptación medida:** 2000×2000 con tres biomas, ríos, agua y 1000
  árboles con rotación aleatoria en ~0.7 s, muy por debajo de 500 MB.

### Fase 6: herramientas para el agente

- **W14. `check` dice qué está mal y dónde, no solo "hay un error".** Cada
  `Issue` lleva `kind` (`unsupported`, `broken_door`, `broken_bed`,
  `broken_plant`, `loose_fluid`, `floating`, `too_new`), posición, bloque y una
  frase. `limit` recorta la lista pero los totales cuentan todo.
- **W15. `fingerprint` hashea nombres y posiciones, no ids ni bytes del
  archivo.** Los ids cambian entre procesos (W6) y los `.litematic` llevan marcas
  de tiempo, así que ninguno de los dos sirve para comparar. Es independiente
  del orden de inserción y de la representación interna (uniforme o paletizada).
  Mundo vacío: 0.
- **W16. Detección de flotantes por relleno desde la capa del suelo**, 26-conexo
  (en diagonal también cuenta como unido), con tope de 2^29 celdas; si se
  supera, se omite y se explica en `notes`. `ground=` permite elegir la capa y
  `floating=False` salta la comprobación en mundos gigantes.
- **W17. Las reglas se deducen del nombre y del estado**, sin tabla por bloque:
  suelo (antorchas, plantas, alfombras, rieles, carteles, velas), pared
  (antorchas, carteles y estandartes de pared, escaleras de mano, botones y
  palancas por `face`), colgantes (linternas), puertas, camas, plantas altas y
  fluidos. Un bloque desconocido no da falso positivo.
- **W18. El agente se guía por un solo documento, `AGENTS.md`, dentro del
  paquete** (`cantera.guide()`, `python -m cantera`). Un test comprueba que cada
  `w.metodo(` citado en la guía existe en `World`, para que la guía no se
  desactualice.
- **W19. Servidor MCP escrito a mano (JSON-RPC por stdio, sin dependencias).**
  Mantiene un `World` entre llamadas. `build` ejecuta código con `exec`, igual
  que un prompt de Python; se avisa en el docstring y solo debe conectarse a
  agentes a los que se les permitiría ejecutar Python. Un error de `build`
  devuelve `isError` con el traceback sin los marcos del servidor y la sesión
  sigue.
- **W20. Los ejemplos son tests.** `casa`, `torre`, `castillo`, `pueblo` y
  `ciudad` se construyen en CI, deben pasar `check()` y dar la misma huella dos
  veces y en otro proceso. El castillo reutiliza la torre y el pueblo la casa.
  Al escribirlos, `check()` encontró dos errores reales míos (una aspillera
  detrás de una escalera de mano; farolas puestas a la altura de otra columna),
  que es el uso buscado.
- **W21. `Issue.block` y `World.get` usan el prefijo `minecraft:`** (igual que
  `materials()`), para que los nombres se puedan copiar de una API a otra.

### Fase 7: integración con la GUI (diseño, 2026-12-11)

Detalle en `2026-12-11-cantera-fase7-gui-design.md`.

- **W22. La GUI se queda con su propio renderer.** La GUI nunca pasó a usar
  `cantera-render` (su `Cargo.toml` no depende de él); W5, el mapa de crates y
  el `CHANGELOG` de la fase 3 dicen lo contrario y se corrigen al cerrar la
  fase 7. Su mallador tiene texturas y formas (escaleras, losas, plantas), así
  que es mejor que los cubos de un color de `cantera-render`; la fase 7 solo
  cambia de dónde lee los bloques.
- **W23. Migración completa de la GUI a `World`.** Un solo documento,
  `EditedWorld` (base `Arc<World>` + capa de ediciones dispersa por
  secciones), para scripts y para modelos convertidos. Se descartó un modo
  aparte solo para scripts (dos documentos y herramientas duplicadas) y
  convertir el `World` del script a una rejilla densa (no aguanta mundos
  grandes: una ciudad de 2000×384×2000 serían ~6 GB).
- **W24. El script corre en un subproceso y llega en un volcado `.cworld`.**
  *(Revisada por W28 y W29: se mantiene "Python fuera de la GUI", pero con un
  worker caliente y un delta por tubería.)* Secciones crudas con paleta por
  nombre (W6) y un hash por sección para re-mallar solo lo que cambió, sin
  gzip. Se descartó Python embebido en la GUI (ata la GUI a una versión de
  Python y un script colgado o una extensión que revienta la tumban) y usar
  `.litematic` como intercambio (el gzip pone en riesgo el objetivo de < 1 s).
- **W25. Las ediciones a mano viven en `script.edits.json`, junto al script.**
  La GUI las aplica al recargar y al exportar, y `World.apply_edits(path)` deja
  que `cantera run`, el MCP o un agente obtengan el mismo resultado.
- **W26. Vigilancia de archivos por sondeo de `mtime`** (~250 ms, con
  debounce), sin el crate `notify`. *(Revisada por W31: el sondeo añadía
  ~125 ms de media.)* Los editores en Windows guardan renombrando archivos y
  el conjunto vigilado (el script y los `.py` locales que importa) es pequeño.

**Revisión por rendimiento (2026-12-11).** Medido con `pueblo`, el diseño
anterior gastaba ~850 ms por recarga para ~30 ms de trabajo real: arrancar
Python (~70 ms), importar numpy (129 ms) y cantera (10–40 ms), el subproceso
completo (720 ms) y el sondeo (~125 ms de media). Ian pidió el diseño más
rápido posible sin importar el trabajo:

- **W27. Objetivo: < 150 ms del guardado al cuadro** con `pueblo` (estimado
  < 100 ms), y sobrecarga < 150 ms (total menos el tiempo del script) con
  `ciudad` y un terreno de 2000×2000. Sustituye al "< 1 s" de la hoja de ruta.
  La ventana nunca se congela.
- **W28. Worker Python caliente de un solo uso.** `python -m cantera._worker`
  arranca antes de hacer falta, precarga `cantera`, `numpy` y los módulos no
  locales de la ejecución anterior, ejecuta un solo script y termina; mientras
  corre ya hay otro de reserva (máximo 2 procesos). Un guardado nuevo mata al
  que corre. Se descartó reutilizar un intérprete (estado sucio entre
  ejecuciones, `importlib.reload` no es fiable con los módulos locales del
  usuario), `fork` (no existe en Windows) y Python embebido (razones de W24;
  el worker caliente da casi la misma latencia).
- **W29. Delta de secciones por la tubería del worker.** El worker duplica su
  descriptor 1 para un protocolo binario con marcos y manda el stdout del
  script al stderr, así que los `print` llegan como un flujo de texto ordenado
  y no pueden corromper el protocolo. Solo viajan las secciones cambiadas o
  nuevas (paleta por nombre + `bits` + palabras de datos tal cual) y las claves
  quitadas; la GUI traduce paletas sin tocar celdas. Se descartó el volcado
  completo `.cworld` (escribir y leer todo en cada recarga) y la memoria
  compartida (propuesta primero en la conversación: los deltas son pequeños,
  la tubería da GB/s y se evita limpiar temporales y mapeos de procesos
  matados; se medirá la primera carga de un mundo enorme).
- **W30. Hash xxh3 de la representación de cada sección**, calculado en el
  worker en paralelo; la GUI guarda los hashes que recibe y los manda con cada
  orden de ejecución, así que no hay dos implementaciones que mantener
  iguales. Un falso "cambió" cuesta un re-mallado de más; un falso "igual"
  solo por colisión de 64 bits. Se descartó un hash canónico del contenido
  (recorrer 4096 celdas por sección) y la huella de W15.
- **W31. Vigilancia con `notify` sobre las carpetas + comprobación de `mtime`
  cada ~1 s** como red de seguridad (eventos perdidos, unidades de red), con
  20 ms de debounce, y sin recargar si los bytes del script y de sus módulos
  locales no cambiaron. Vigilar carpetas y filtrar por nombre resuelve los
  guardados por renombrado que motivaron W26.
- **W32. `check()` incremental.** Las reglas por bloque solo miran vecinos a 1
  bloque en los ejes, así que la GUI recalcula las secciones cambiadas y sus 6
  vecinas y guarda un caché de avisos por sección. La regla de flotantes
  (global) corre después del cuadro, en segundo plano, y se cancela si llega
  otra recarga.
- **W33. Render de la GUI para mundos grandes:** fusión de caras de cubo
  completo con la misma textura (UV repetida con `fract` y
  `textureSampleGrad`), LOD lejano con el color medio de la textura, descarte
  de chunks por frustum y buffers reutilizados. Las formas no cúbicas y el pick
  no cambian.
- **W33b. `check_sections` depende de las 26 secciones vecinas.** Un andamio
  se sostiene hasta 6 bloques en horizontal de una columna apoyada, y 6 < 16,
  así que el resultado de una sección depende de ella y de las 26 que la
  rodean (antes bastaban 6). `check_sections` reúne los `BlockId` de ese
  anillo y `check_ring(keys)` da las secciones que hay que volver a
  comprobar tras una edición (lo usan `recheck` de la GUI y los tests
  incrementales). `CheckOptions.gameplay` (apagado por defecto) activa
  `blocked_access`: puertas con un bloque sólido delante o detrás y escaleras
  con menos de 2 bloques libres encima.
- **W34. La capa de ediciones guarda cada sección en un `Arc` y un relleno
  marca todas sus celdas como edición.** Clonar un `EditedWorld` (instantánea
  para el render o el guardado) copia punteros por sección, no celdas; solo la
  sección que se escribe se duplica. `plan_fill` escribe el bloque también
  donde la base ya lo muestra, para que el relleno siga ahí cuando el script
  cambie la base; `plan_set` sí omite las celdas que no cambian lo visible.
- **W35. `slice_text` es texto determinista y de tamaño acotado.**
  `World::slice_text(SliceAxis::{Y,X,Z}, region)` dibuja un plano con un
  carácter ASCII por bloque (`.` es aire), coordenadas exactas en los bordes
  y una leyenda. Los símbolos salen solo de los nombres canónicos y sus
  conteos (flechas `^ v < >` para `facing`, `+ # = _ : ~ *` por familia, un
  pool fijo de respaldo y `?` si hay más estados que símbolos), nunca del
  `BlockId` interno, así que dos procesos dan el mismo texto. El lado máximo
  es `MAX_SLICE_SIDE = 128`; más allá devuelve un error que pide `region=`.
  (El plan lo numeraba W34, que ya estaba en uso.)
- **W36. `World::connect` rellena el estado de conexión desde una instantánea.**
  Vallas, muros, paneles, barrotes y escaleras guardan a sus vecinos en el
  estado (`north=true`, `east=low`, `shape=inner_left`). `connect(region)`
  clona el mapa de `Arc<Section>` (solo punteros), clasifica cada `BlockId`
  una vez (`Role`), descarta en paralelo las secciones sin ningún bloque
  conectable (su `Arc` no se toca ni se marca sucia) y calcula el estado
  nuevo de cada celda leyendo solo la instantánea, así que el resultado no
  depende del orden ni de los hilos. Las reglas de escaleras son las del
  juego (`StairBlock.getStairsShape`); un bloque al que le falta una
  propiedad cuenta como su valor por defecto, de modo que una segunda llamada
  devuelve 0 y rotar/espejar con `paste` conmuta con `connect`.
  (El plan lo numeraba W35.)
- **W37. Los marcadores de errores se dibujan sobre la imagen terminada.**
  `IssueMarker { region, kind }` viaja en `Options.markers`; `overlay::markers`
  proyecta las 12 aristas del bloque (con un margen de 0.03) con un halo
  oscuro y el color del tipo (rojo estructura y física, cian fluido, ámbar
  global) y una cruz en el centro. Va después del GPU o la CPU y de la
  cuadrícula, así que se ve aunque un muro tape el bloque, da lo mismo en
  los dos motores y no invalida las mallas de `Scene` ni los buffers de
  `wgpu`. En `slice_image` solo cuentan los marcadores a menos de un bloque de
  la capa. Si un bloque sale en dos informes (una antorcha sin soporte es
  también un grupo flotante), los tipos amplios se dibujan antes y el
  específico queda encima.
- **W38. `render(highlight_issues=)` acepta tres formas.** `True` ejecuta
  `check()` (suelo incluido, `limit=500`, sin `gameplay`) dentro de
  `py.detach`; un `CheckReport` o un iterable de `Issue` se usan tal cual, sin
  volver a comprobar, para poder filtrar un tipo o pasar
  `w.check(gameplay=True)`. Cualquier otro valor es un `TypeError` que nombra
  `World.render(highlight_issues)`. (El plan lo numeraba W36 y W37.)
- **W39. La translucidez se decide por material, no por estado.** `look`
  da un alfa por nombre (cristal 110, agua 150, hielo 160, miel y slime 170,
  hoja 205, cristal tintado 215) y el mallador oculta la cara entre dos
  bloques con el mismo color y alfa aunque su estado cambie (agua de
  distinto nivel, hojas con otra distancia). Entre materiales distintos se
  dibujan las dos caras y las translúcidas se ordenan por profundidad. La
  vista previa de `cantera-gui` usa su propio mallador con texturas y no mezcla
  el alfa de los bloques.

### Verificación del criterio de la fase 6

Una sesión headless de Claude Code (`claude -p`, v2.1.314) en una carpeta
vacía, con solo la skill `cantera-build`, construyó una aldea (6 casas, calles,
16 farolas, 7 árboles, 3844 bloques) sin bucles sobre bloques y terminó con
`check()` limpio, que se repitió por separado. Es una corrida, no una
estadística.

### Verificación del criterio de la fase 7

Medido en `--release` con el worker real (`cantera._worker`) + `Pool` +
`ScriptSession` + `mesh_keys` + `recheck` (`tests/worker.rs::measure_reload_latency`,
5 repeticiones cambiando 1 bloque por guardado; añadir 20 ms de debounce de
`notify`):

| Ejemplo | Primera carga | Mediana recarga (total) | Script | Sobrecarga | Objetivo |
|---|---:|---:|---:|---:|---|
| `pueblo.py` (160×160, 1.06 M bloques) | 68.3 ms | 21.2 ms (+20 ms debounce ≈ 41 ms) | 17.7 ms | 3.5 ms | total < 150 ms |
| `ciudad.py` (320×320, 6.4 M bloques) | 190.4 ms | 94.6 ms | 86.5 ms | 8.1 ms (+20 ms ≈ 28 ms) | sobrecarga < 150 ms |
| `terreno.py` (2000×2000) | 2770.9 ms | 608.8 ms | 509.8 ms | 98.4 ms (+20 ms ≈ 118 ms) | sobrecarga < 150 ms |

Las ediciones a mano sobreviven la recarga y `w.apply_edits(...)` en Python
produce la misma huella que `EditedWorld::materialize()` (verificado por
`script::tests::edits_json_roundtrip_matches_python`).

## 4. Qué no está cubierto

- **Comprobación dentro del juego.** Las escaleras y puertas rotadas, y las
  reglas de `check`, se prueban por estado de bloque y contra tablas; falta
  abrir los `.litematic` de los ejemplos en Minecraft con Litematica.
- **Fase 8** (exportar a mundo `.mca`): ver la hoja de ruta.
- **`check` no conoce todas las reglas del juego**: no valida tamaños de
  portales, spawn de mobs ni redstone; las reglas de soporte cubren los casos más comunes.
- **El render no dibuja todos los bloques no cúbicos**: escaleras (con
  esquinas), losas, puertas, trampillas, plantas, los brazos de vallas, muros
  y paneles, camas, cofres, yunques, botones, placas de presión, escaleras de
  mano, cadenas, faroles y campanas se ven con una caja aproximada (sin las
  patas de la cama ni el marco de la campana); el resto (palancas, hogueras,
  alfombras de musgo...) sigue como cubo. Para los estados finos están `check`, `describe` y
  `slice_text`.

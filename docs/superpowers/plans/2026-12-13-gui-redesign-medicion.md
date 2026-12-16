# Rediseño de cantera-gui — medición de rendimiento

Procedimiento:
- `cargo build --release -p cantera-gui`;
- `CANTERA_FPS=1 timeout 30 ./target/release/cantera-gui.exe local/real/DamagedHelmet.glb 2> log`
  (con `CANTERA_FPS` el vsync se desactiva y se repinta cada frame);
- se promedian las líneas `frame … ms` del log, sin las 3 primeras (carga).

Equipo: Intel UHD Graphics (integrada), ventana maximizada, escala 1.5.
Modelo: `DamagedHelmet.glb`, tamaño 64 (lado mayor), cámara quieta.

| Momento | Commit | ms promedio | muestras |
|---|---|---|---|
| Base (antes del rediseño) | Tarea 1 | 4.06 | 55 |
| Final (rediseño completo) | 167fcc1 | 3.63 / 3.67 (dos corridas) | 64 / 64 |

Resultado: −10 % frente a la base, dentro del criterio (≤ 5 % peor).

La medición de frame requiere ventana GUI interactiva y queda pendiente en este
entorno. La latencia de recarga requiere `CANTERA_TEST_PYTHON` y también queda
pendiente.

## Medición del sub-plan 1 (Tarea 8)

| Medición | Resultado | Estado |
|---|---:|---|
| `bake_all_under_budget` (cliente 26.2, estados muestreados) | 1.525 s release; presupuesto 1.85 s | Dentro del límite |
| `blocks_showcase_mesh` (Criterion) | 1.3920 ms [1.3825, 1.4023] | Medido |
| `big_world` construcción y serialización parcial (3 corridas release) | mediana 1.88 s total (1.86, 1.88, 1.91 s); 81.6 MB; 43,710,529 bloques; guardados en la corrida mediana: litematic 76.19 ms, schem 83.01 ms | Dentro del límite (≤ 1.96 s) |
| Frame GUI | — | Pendiente: requiere ventana interactiva |
| Latencia de recarga (`pueblo`, `ciudad`, `terreno`) | — | Pendiente: `CANTERA_TEST_PYTHON` no está configurado y `python` no tiene instalado `cantera` |

## Medición del sub-plan 2 (Tarea 6)

Fecha: 2026-12-16.

| Medición | Resultado | Estado |
|---|---:|---|
| `big_world` (3 corridas release, mediana) | 1.89 s; 81.6 MB; 43,710,529 bloques | Dentro del límite (≤ 1.96 s y ≤ 86 MB) |
| `signs_heavy` (3 muestras release, mediana) | carteles 6.976 ms; piedra 7.212 ms; 96.7 % del tiempo de piedra | Dentro del límite (≤ 115 %) |
| Frame GUI con `DamagedHelmet.glb` | Pendiente: falta el archivo `.glb`. |
| Latencia de recarga | Pendiente: falta `CANTERA_TEST_PYTHON`. |

## Medición del sub-plan 2 (Tarea 7)

Fecha: 2026-12-16. Cliente: `26.2.jar`; benches en perfil release.

| Medición | Resultado | Estado |
|---|---:|---|
| `signs_heavy` (3 muestras, mediana) | carteles 6.913 ms; piedra 6.706 ms; 103.1 % del tiempo de piedra | Dentro del límite (≤ 115 %) |
| `blocks_showcase_mesh` (Criterion, 100 muestras) | 1.3821 ms [1.3730, 1.3920] | Medido; sin cambio significativo frente a la referencia |
| `all_entities` (3 pruebas con jar real) | 3 passed; 0 failed; 1.53 s | En verde |

## Medición del sub-plan 3 (Tarea 3)

Fecha: 2026-12-16. Cliente: `26.2.jar`; benches y prueba en perfil release.

| Medición | Resultado | Estado |
|---|---:|---|
| `every_translucent_block_classified` (`CANTERA_TEST_JAR`, 26.2) | 1 passed; agua, hielo, 16 cristales tintados, 16 paneles tintados, slime, miel y portal: `Translucent`; `tinted_glass`: se imprime y se acepta `Translucent` o `Cutout` | En verde |
| `ocean_frame`, GPU offscreen (`cantera-render`, cámara rasante, 640×360; agua 256×256×32) | 163,840 quads; primer render (mallado + frame) 20.245 s; 5 frames calientes: 48.062, 44.905, 45.874, 40.742, 36.115 ms; mediana 44.905 ms | Medido sin ventana |
| Escena de piedra equivalente, GPU offscreen | 640 quads; primer render 2.398 s; 5 frames calientes: 2.266, 1.355, 1.071, 0.949, 1.029 ms; mediana 1.071 ms | Comparación del bench |
| `ocean_frame` frente a piedra | 41.93× por frame caliente; primer render 8.44× | Medido |
| `big_world` (3 corridas release) | 1.87, 1.88, 1.88 s (mediana 1.88 s); 81.6 MB; 43,710,529 bloques | Dentro del límite (≤ 1.96 s y ≤ 86 MB) |
| Frame GUI con `DamagedHelmet.glb` | Pendiente: no existe `local/real/DamagedHelmet.glb` en este entorno. El bench mide mallado, ordenamiento translúcido y render GPU offscreen de `cantera-render`; no equivale al frame GUI real ni permite verificar el límite ≤ 1.5× de DamagedHelmet. | Pendiente de medición GUI real |
| Latencia de recarga | Pendiente: `CANTERA_TEST_PYTHON` no está configurado; prueba release omitida correctamente. | Pendiente |

El bench reporta el primer render por separado porque incluye construir el mallado. Los frames calientes reutilizan la escena y miden la preparación/render offscreen, incluido el ordenamiento de los quads translúcidos. En ambos casos se comparan exactamente las mismas dimensiones, cámara, resolución y backend GPU. El coste del océano queda documentado como referencia reproducible; el frame GUI real sigue pendiente.

### Optimización de océano (en curso)

Medición local GPU offscreen, 256×256×32, 640×360. La línea base reproducida fue 21.523 s de primer render y 37.399 ms de frame caliente frente a 2.288 s y 0.946 ms en piedra. Tras descartar celdas interiores, cachear la clasificación y reutilizar la geometría y los buffers ordenados, una corrida dio 0.280 s y 4.703 ms frente a 0.178 s y 0.910 ms: **1.58× y 5.17×**, respectivamente. Estos valores aún no cumplen el objetivo y no son la mediana de tres corridas.

El perfil de otra corrida midió, para el océano, 63.95 ms de mallado, 12.80 ms de preparación de geometría, 6.30 ms de construcción de buffers opacos y 30.55 ms de ordenación/subida translúcida; el resto de la primera llamada GPU incluyó inicialización y dibujo. En caliente, el mallado fue 0.015 ms, preparación 0.95–1.34 ms, ordenación/subida 0.002–0.005 ms y la llamada GPU completa 3.0–3.7 ms. Las caras internas se descartan: los 163.840 quads son superficie, fondo y laterales; aún falta reducir el coste de procesar y dibujar esa geometría sin cambiar la composición.

Tres corridas finales sin perfilado: océano primer render 280.278, 291.547 y 272.832 ms (mediana 280.278 ms), frames calientes 4.703, 4.242 y 4.325 ms (mediana 4.325 ms). Piedra: primer render 177.712, 158.527 y 157.668 ms (mediana 158.527 ms), frames calientes 0.910, 0.987 y 0.879 ms (mediana 0.910 ms). Cocientes entre medianas: **1.77× primer render y 4.75× frame**, fuera del objetivo.

`big_world` release, tres corridas: 1.86, 1.83 y 1.87 s (mediana 1.86 s); 81.6 MB en las tres, dentro de los límites.

### Segunda optimización del océano (16-12-2026)

La piedra combina caras coplanares por sección mediante un barrido greedy. El agua sin texturas ahora combina rectángulos coplanares del mismo estado y color en dos ejes, manteniendo separadas las caras inclinadas. Los quads bajan de 163.840 a 640. Las caras con atlas conservan su geometría original: repetir las texturas en ambos rasterizadores y preservar exactamente la composición translúcida sigue pendiente, por lo que esta mejora solo se ha medido sin cliente activo.

Tres corridas release GPU offscreen: océano, primer render 251,043 / 226,958 / 231,294 ms (mediana 231,294 ms), frame caliente 1,299 / 0,888 / 0,996 ms (mediana 0,996 ms); piedra, primer render 190,498 / 173,365 / 168,420 ms (mediana 173,365 ms), frame caliente 0,905 / 0,966 / 0,910 ms (mediana 0,910 ms). Cocientes entre medianas: 1,334× primer render y 1,095× frame, ambos dentro de 1,5×. Referencia anterior: 280,278 ms y 4,325 ms frente a 158,527 ms y 0,910 ms (1,77× y 4,75×).

La prueba `water_merge_preserves_pixels` compara el raster CPU de una superficie plana sin textura con y sin fusión. No verifica texturas, perspectivas arbitrarias ni composición con otros objetos translúcidos.

`big_world` release, tres corridas: 1,89 / 1,89 / 2,31 s, mediana 1,89 s; 81,6 MB en todas. La mediana cumple los límites de 1,96 s y 86 MB; la tercera corrida individual fue más lenta.

### Medición de océano texturizado (2026-12-16)

Cliente: `C:/Users/Usuario/Desktop/xddd/cantera/local/26.2.jar`. Bench release GPU offscreen, `-j 2`, procesos independientes para `water` y `stone`; misma escena, posiciones relativas de cámara y resolución 640×360. Añadí `CANTERA_OCEAN_BENCH_SIDE` al bench para poder reducir el lado y recentrar la cámara, sin tocar código de producción.

256×256×32 produjo `wgpu error: Out of Memory` y el renderer cayó a CPU (agua: 6,773 ms primer render, 1,239 ms caliente; RAM libre antes: 10,05 GB). 192×192×32 también dio OOM y caída a CPU en dos intentos (agua: 2,539 y 2,410 s primer render; 1,169 y 1,159 ms caliente). El primer tamaño que completó en GPU para ambos materiales fue 128×128×32. Antes de las corridas comparativas había entre 10,64 y 10,98 GB de RAM del sistema libres; la reconfirmación del OOM a 192 tuvo 10,67 GB libres. La reducción fue por OOM de GPU, no por falta de RAM del sistema.

| Material texturizado | Primer render (3 corridas) | Mediana primer render | Medianas calientes por corrida | Mediana caliente |
|---|---:|---:|---:|---:|
| Agua | 1,949 / 1,783 / 1,841 s | 1,841 s | 1,545 / 1,349 / 1,259 ms | 1,349 ms |
| Piedra | 28,265 / 28,260 / 28,389 s | 28,265 s | 0,984 / 0,984 / 1,026 ms | 0,984 ms |

Los cocientes agua/piedra entre medianas son 0,065× en primer render y **1,37× en frame caliente**; cumple el objetivo de ≤ 1,5× en frame caliente. Tres frames calientes internos por proceso se imprimieron para calcular la mediana de cada corrida.

Pico observado del proceso de piedra: aproximadamente 866 MB de working set. Perfil adicional, fuera de las tres muestras: `mesh=28,330 s`, `geometry=41 µs`, `gpu_or_cpu=181 ms`; en llamadas calientes, mesh y geometría quedan en pocos microsegundos y GPU tarda ~0,9–1,8 ms. La demora se concentra en el recorrido/construcción del mesh durante `scene.update` (incluida la preparación de texturas/atlas); el perfil no desglosa cada asignación de memoria por separado. La geometría ya fusionada acaba en 192 quads y no explica los 28 s de GPU. No se corrigió en este encargo de medición.

`big_world` release, `-j 2`, tres corridas: 1,86 / 1,85 / 1,86 s; mediana **1,86 s**. Memoria medida: **81,6 MB** en las tres; 43.710.529 bloques. Cumple ≤ 1,96 s y ≤ 86 MB.


### Optimización de mallado y atlas texturizados (2026-12-16)

Se midió en release, sin red, con `-j 1`, `local/26.2.jar`, resolución 640×360 y procesos independientes por material. Los resultados pueden variar por la carga concurrente de esta máquina. La medición previa de piedra texturizada a 128 fue 28,265 s de mediana para el primer render; en esta sesión, antes de las correcciones, una corrida dio 38,908 s, de los cuales 38,222 s correspondieron al mallado.

El caché de modelos usaba la semilla completa y horneaba repetidamente las cuatro variantes periódicas de piedra. Ahora normaliza la semilla al período común de las elecciones, conservando pesos y multipartes; el recorrido de caras reutiliza los modelos de oclusión por sección. La mediana posterior del primer render de piedra texturizada a 128 fue **496,161 ms** (513,302 / 496,161 / 473,836 ms); su mediana de mallado fue **326,378 ms** (326,378 / 329,019 / 304,829 ms). La piedra sin cliente dio 360,124 / 334,442 / 387,689 ms, mediana **360,124 ms**, para el primer render; el bench ejecuta agua antes de piedra dentro de cada uno de esos procesos, por lo que esta referencia no es un proceso exclusivo para piedra. Agua texturizada a 128 dio 1,152 / 1,714 / 3,931 s, mediana **1,714 s**.

El mallado aislado de piedra sin cliente en esas mismas corridas fue 15,255 / 14,479 / 13,184 ms (mediana 14,479 ms); por tanto, aunque el primer render total queda dentro de 2×, el mallado texturizado aislado sigue siendo mucho más lento.

El OOM se reprodujo mientras se subían atlas de 4 y 16 MiB por grupo de quads translúcidos; ocurrió al crear la textura del grupo 390. Se reutilizan ahora los atlas con contenido idéntico y se agrupan los quads consecutivos compatibles, sin alterar su orden de transparencia. Antes, agua a 256 caía a CPU por OOM; después, ambos materiales completaron en GPU:

| Material, 256×256×32 | Primer render, 3 procesos | Mediana primer render | Medianas de frame caliente | Mediana caliente |
|---|---|---:|---|---:|
| Agua | 2,463 / 1,912 / 1,706 s | 1,912 s | 1,568 / 1,238 / 1,316 ms | 1,316 ms |
| Piedra | 1,670 / 1,584 / 1,587 s | 1,587 s | 1,033 / 0,950 / 1,017 ms | 1,017 ms |

La relación de medianas calientes agua/piedra fue **1,29×**. `big_world` pasó: construcción aproximada 1,76 / 1,76 / 1,70 s, mediana **1,76 s**, y **81,6 MiB** en cada corrida. El tiempo total de la prueba también incluye exportación y lectura.

Las pruebas nuevas comprueban el número de horneados para variantes independientes y ponderadas, la reutilización de oclusión por sección, la agrupación de atlas iguales y píxeles CPU con atlas sintéticos antes y después de compartirlos.

## Cierre de todos-los-bloques (2026-12-16)

Release, `DamagedHelmet.glb`. Conversor: proceso completo, una corrida en
frío y siete medidas alternando binarios; mediana en milisegundos. Base:
`7ba6c00~1` (antes de los colores por cara).

### Regresión del conversor

Bisección a tamaño 128 / 256: `7ba6c00~1` 285–289 / 609 ms; `7ba6c00`
315 / 754 ms; HEAD antes del arreglo 315–325 / 750–790 ms. Causa: `CellColor`
pasó de ~44 a ~140 bytes con las sumas de color por cara, que casi ninguna
conversión lee. Arreglo (`e9b1d4a`): las sumas viven en un `FaceMap` aparte
que solo se llena cuando la paleta tiene caras distintas
(`Resolved::needs_faces`); `CellColor` guarda una máscara de un byte.

| Caso | Base | Ahora | Cambio |
|---|---:|---:|---:|
| 128, colores integrados | 278–285 | 287–293 | +0,7 a +5,4 % |
| 256, colores integrados | 583 | 620 | +6,3 % |
| 128, `--colors colors26.json` | 278 | 293 | +5,4 % |
| 256, `--colors colors26.json` | 572 | 614 | +7,3 % |
| 128, `--slopes` | 335 | 385 | +14,9 % |

La salida es idéntica bloque a bloque a la base (sin colores) y al binario
anterior al arreglo (con colores y con `--slopes`). `--slopes` tardaba 5,5 s
desde los commits de formas parciales: medía la geometría de 16 candidatos
(16³ vóxeles cada uno) por celda; ahora la mide una vez por conversión. El
+15 % restante es el trabajo nuevo de formas parciales.

### Latencia de recarga

`measure_reload_latency` con `CANTERA_TEST_PYTHON=.venv/Scripts/python.exe`.
Antes del arreglo `5a6cd1f`, el mallador pedía el fluido de cada celda
formateando y analizando el nombre del bloque tres veces: `pueblo` 206 ms de
recarga y la primera carga de `terreno` 146 s.

| Ejemplo | Recarga (mediana, 3 corridas) | Referencia | Primera carga |
|---|---:|---:|---:|
| `pueblo` | 33,6 / 34,1 / 34,2 ms | 33 ms | 47 ms |
| `ciudad` | 92,2 / 92,7 / 93,4 ms | 95 ms | 194–205 ms |
| `terreno` | 518 / 548 / 571 ms | 500 ms | 3,1–3,5 s |

`pueblo` y `ciudad` cumplen ≤ +5 %. En `terreno` la sobrecarga propia
(77–97 ms) queda en o bajo la de referencia (98 ms); la variación viene del
tiempo del script de Python (445–473 ms frente a 510 ms de referencia). La
primera carga de `terreno` sigue ~1,2× la de fase 7 (2,8 s).

### Resto de la restricción global

| Medición | Resultado | Límite |
|---|---:|---:|
| Frame GUI, `DamagedHelmet.glb` | 2,00 ms | ≤ 3,81 ms |
| `big_world` (3 corridas) | construcción 1,51 / 1,72 / 1,66 s, 81,6 MB | ≤ 1,96 s, ≤ 86 MB |
| `blocks_showcase_mesh` | 1,20–1,23 ms tras `8f10baa` | línea base 1,39 ms |

### Bisección de `blocks_showcase_mesh`

Se compilaron los commits con `cargo bench -p cantera-world --bench blocks_showcase --no-run`
en un worktree con `CARGO_TARGET_DIR` absoluto. Se ejecutaron los binarios
secuencialmente, sin la GUI abierta, en el mismo procesador lógico con 2 s de
calentamiento, 4 s de medición y 30 muestras por corrida.

| Commit | Estimación de Criterion |
|---|---:|
| `48fd695` (referencia) | 1,380 / 1,381 ms |
| `a70f301` (el mallador incorpora fluidos) | 2,528 ms |
| `875902c` | 1,614 ms |
| `1a49b48` | 1,694 ms |
| `d85668c` (antes del arreglo) | 1,653 / 1,631 ms |
| `8f10baa` | 1,233 / 1,200 ms |

`a70f301` introdujo consultas de fluidos en los barridos de la sección, con
lecturas del nombre por celda. Los commits siguientes amortizaron la
clasificación. Aún quedaban un recorrido previo completo y búsquedas
separadas para apariencia y fluidos. `8f10baa` consulta ambos datos juntos y
salta las celdas de aire antes de buscar en caché. La rejilla del benchmark
usa el catálogo incorporado y los estados por defecto, sin abrir un cliente.

### Revisión visual con el cliente 26.2

Se abrió `local/real/DamagedHelmet.glb` a 64 bloques y se revisó una escena
auxiliar de 205 bloques con el mismo `local/26.2.jar`. La escena reúne
escaleras de roble, vallas conectadas, antorchas normal y de almas, amapola,
hierba, helecho, agua con una valla anegada, hojas de roble y abeto, césped
y carteles de pie y colgantes con texto. Se comprobó el detalle de las caras
superiores ampliando y girando la escena.

`fbd08ba` completa las propiedades omitidas de escaleras, césped y carteles
colgantes. `67246af` ajusta el orden de los vértices de las caras horneadas a su
normal y conserva la correspondencia con las UV. Así se recuperaron las
caras superiores del césped y de los peldaños en el visor.

### Frame con el selector de reemplazo

Compilaciones en release con `CANTERA_FPS=1`, cliente 26.2 y
`DamagedHelmet.glb` a 64 bloques. El diagnóstico registró el tiempo real
entre frames en lotes de 120 y guardó también el lote parcial al abrir o
cerrar el selector. Para la referencia cerrada se tomaron los últimos
10 lotes completos después de cargar la escena.

| Sesión | Selector | Frames | Media | Máximo |
|---|---|---:|---:|---:|
| Referencia `d85668c` | Cerrado | 1.200 | 3,90 ms | 9,64 ms |
| Primera corrida | Cerrado después de la prueba | 1.200 | 5,02 ms | 10,65 ms |
| Primera corrida | Abierto | 1.593 | 4,60 ms | 13,04 ms |
| Repetición | Cerrado después de la prueba | 1.080 | 4,55 ms | 9,76 ms |
| Repetición, con cambio al filtro de fluidos | Abierto | 4.027 | 4,44 ms | 17,89 ms |

En una sesión separada que incluyó una captura con el selector abierto, el
máximo fue de 20,05 ms. El límite de 16 ms se cumplió en la primera corrida.
La repetición lo superó en el último lote parcial. Las muestras cerradas
tuvieron medias superiores a la referencia, aunque el máximo quedó entre
9,76 y 10,65 ms. Esas corridas dejaron el criterio de cierre pendiente.

#### Cierre del presupuesto de 16 ms

Una traza por frame mostró picos en el frame posterior a cada escritura
periódica de `CANTERA_FPS`, incluso con el selector cerrado. Se movió la
escritura a un hilo de diagnóstico con una cola no bloqueante. El selector
limita la cola a ocho solicitudes activas, cancela las pendientes al cambiar
de filtro o cerrar y sube una miniatura por frame. Las miniaturas renderizan
en un pool de un hilo de Rayon.

Se repitió la prueba en release con `CANTERA_FPS=1`, `local/26.2.jar` y
`DamagedHelmet.glb` a 64 bloques. La salida se redirigió a un archivo. Cada
corrida empezó con una apertura en frío y cambió al filtro de fluidos. La
segunda también cambió al filtro de madera. Se midió el intervalo real entre
frames, incluyendo los de apertura, filtrado y cierre. Las comparaciones con
el selector cerrado usan los 1.200 frames anteriores y los 1.200 posteriores
a la apertura y al cierre, respectivamente.

| Corrida | Selector | Frames | Media | P99 | Máximo |
|---|---|---:|---:|---:|---:|
| A | Cerrado antes | 1.200 | 4,939 ms | 9,824 ms | 13,792 ms |
| A | Abierto y transiciones | 3.102 | 4,498 ms | 8,860 ms | 13,124 ms |
| A | Cerrado después | 1.200 | 4,848 ms | 8,461 ms | 9,861 ms |
| B | Cerrado antes | 1.200 | 4,929 ms | 10,798 ms | 13,427 ms |
| B | Abierto y transiciones | 3.178 | 4,607 ms | 8,982 ms | 11,799 ms |
| B | Cerrado después | 1.200 | 4,879 ms | 8,439 ms | 9,649 ms |

Los 6.280 frames medidos con el selector abierto o en transición quedaron
dentro de 16 ms. La media, el P99 y el máximo bajaron al cerrar en ambas
corridas.

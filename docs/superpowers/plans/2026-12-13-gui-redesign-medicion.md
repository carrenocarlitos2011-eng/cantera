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

### Optimizaci?n de oc?ano (en curso)

Medici?n local GPU offscreen, 256?256?32, 640?360. La l?nea base reproducida fue 21.523 s de primer render y 37.399 ms de frame caliente frente a 2.288 s y 0.946 ms en piedra. Tras descartar celdas interiores, cachear la clasificaci?n y reutilizar la geometr?a y los buffers ordenados, una corrida dio 0.280 s y 4.703 ms frente a 0.178 s y 0.910 ms: **1.58? y 5.17?**, respectivamente. Estos valores a?n no cumplen el objetivo y no son la mediana de tres corridas.

El perfil de otra corrida midi?, para el oc?ano, 63.95 ms de mallado, 12.80 ms de preparaci?n de geometr?a, 6.30 ms de construcci?n de buffers opacos y 30.55 ms de ordenaci?n/subida transl?cida; el resto de la primera llamada GPU incluy? inicializaci?n y dibujo. En caliente, el mallado fue 0.015 ms, preparaci?n 0.95?1.34 ms, ordenaci?n/subida 0.002?0.005 ms y la llamada GPU completa 3.0?3.7 ms. Las caras internas se descartan: los 163.840 quads son superficie, fondo y laterales; a?n falta reducir el coste de procesar y dibujar esa geometr?a sin cambiar la composici?n.

Tres corridas finales sin perfilado: oc?ano primer render 280.278, 291.547 y 272.832 ms (mediana 280.278 ms), frames calientes 4.703, 4.242 y 4.325 ms (mediana 4.325 ms). Piedra: primer render 177.712, 158.527 y 157.668 ms (mediana 158.527 ms), frames calientes 0.910, 0.987 y 0.879 ms (mediana 0.910 ms). Cocientes entre medianas: **1.77? primer render y 4.75? frame**, fuera del objetivo.

`big_world` release, tres corridas: 1.86, 1.83 y 1.87 s (mediana 1.86 s); 81.6 MB en las tres, dentro de los l?mites.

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

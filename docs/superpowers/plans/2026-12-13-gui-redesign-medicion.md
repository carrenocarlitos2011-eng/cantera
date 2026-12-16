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

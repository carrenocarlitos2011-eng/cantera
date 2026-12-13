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

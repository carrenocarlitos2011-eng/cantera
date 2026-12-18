# cantera

## Aprobación para comunicaciones externas

- No envíes correos ni otros mensajes externos sin aprobación explícita del usuario sobre el contenido concreto y los destinatarios concretos.
- La aprobación de buscar contactos, preparar borradores o hacer una campaña no autoriza el envío. Muestra los mensajes finales y la lista de destinatarios, y espera aprobación antes de enviarlos.
- Envía únicamente el contenido y a los destinatarios aprobados. No hagas envíos adicionales ni versiones alternativas sin nueva aprobación.

Workspace en Rust (edición 2021) + extensión en Python para convertir modelos 3D (`glTF`/`GLB`, `OBJ`, `STL`) o scripts de Python en construcciones de Minecraft Java 1.20+ (`.schem`, `.litematic`, Anvil).

## Crates (`crates/`)
- `cantera-core`: catálogo de bloques (`BlockCatalog`, `BlockRegistry`), estados/propiedades, horneado de modelos de cliente (`BakedCache`), tablas de color, muestreo/conversión 3D y exportación.
- `cantera-world`: grilla de vóxeles, regiones, entidades de bloque y edición con historial (undo/redo).
- `cantera-render`: renderizado CPU y GPU (`wgpu`) de mundos y miniaturas.
- `cantera-gui`: aplicación de escritorio (`eframe`/`egui` + `wgpu`) con visor 3D, editor, herramientas y puente en vivo con Python/MCP.
- `cantera-cli`: binario CLI (`cantera`).
- `cantera-py`: extensión Python (`maturin`, servidor MCP `python -m cantera.mcp`). Queda fuera de `default-members` en `Cargo.toml` para no requerir enlace con Python en `cargo build` normal.

## Comandos útiles
- Formato y lint:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --offline -j 2 -- -D warnings`
- Pruebas Rust:
  - `cargo test --workspace --offline -j 2`
  - Pruebas que requieren jar real de Minecraft: definir `CANTERA_TEST_JAR` (ej. `local/26.2.jar`) y pasar `-- --include-ignored`.
- Compilar GUI en release (el binario `debug` pesa >600 MB por símbolos; `release` ~24 MB):
  - `cargo build --release -p cantera-gui`
- Extensión Python:
  - `.venv/Scripts/maturin develop --release -m crates/cantera-py/Cargo.toml` (con `VIRTUAL_ENV=.venv`) y `pytest crates/cantera-py/tests`.

## Notas
- `local/` contiene jars de cliente y archivos locales de prueba (no modificar ni asumir en CI sin `CANTERA_TEST_JAR`).
- El estado reciente del proyecto y mediciones está en `docs/proximos-pasos/estado-actual.md`.

# Verificación dentro de Minecraft

Los ejemplos de `crates/cantera-py/examples/` se prueban a mano en el juego,
porque ningún test automático ve cómo Minecraft interpreta un bloque.

## Preparación (hecha)

```
.venv/Scripts/python crates/cantera-py/examples/_generar_todos.py
```

Escribe `casa`, `torre`, `castillo`, `pueblo` y `ciudad` como `.litematic` y
`.schem` en `local/verificacion/` (esa carpeta no se versiona). Resultado de
la última ejecución, antes de abrir el juego:

| Ejemplo | Bloques | `w.check()` | Avisos al exportar |
| --- | ---: | ---: | ---: |
| casa | 381 | 0 | 0 |
| torre | 1334 | 0 | 0 |
| castillo | 43 758 | 0 | 0 |
| pueblo | 1 060 653 | 0 | 0 |
| ciudad | 6 443 482 | 0 | 0 |

## Comprobación automática de los archivos (hecha)

Los 10 archivos de `local/verificacion/` se volvieron a leer y se pegaron en un
`World` vacío: para cada uno, los bloques con todos sus estados (orientación de
escaleras y mitad, mitades de puertas, conexiones de vallas) coinciden
exactamente con los del ejemplo original y `w.check()` da 0 problemas. Esto
cubre que el archivo dice lo correcto; falta ver cómo lo interpreta el juego.

## Qué hacer (necesita Minecraft Java, Litematica y WorldEdit)

1. Crea un mundo creativo plano de la versión que usas.
2. Copia `local/verificacion/*.litematic` a `schematics/` (Litematica) y
   `*.schem` a `config/worldedit/schematics/` (WorldEdit).
3. Pega cada `.litematic` con Litematica y cada `.schem` con
   `//schem load <nombre>` y `//paste` en un sitio libre.
4. Marca la lista de abajo y haz una captura por ejemplo en
   `docs/media/verificacion/<ejemplo>.png`.

## Checklist por ejemplo

Repite para `casa`, `torre`, `castillo`, `pueblo` y `ciudad`, tanto en
`.litematic` como en `.schem`:

- [x] Carga sin aviso de bloque desconocido ni bloque que falte.
- [x] Escaleras con la orientación y la mitad (arriba/abajo) correctas; los
  tejados cierran sin huecos.
- [x] Las puertas, giradas, abren por el lado correcto y tienen las dos mitades.
- [x] Vallas, muros y paneles de cristal conectados con sus vecinos.
- [x] Nada flotando (compara con `w.check()`, que da 0 problemas).
- [x] La paleta del material coincide con el resumen de `w.materials("md")`.
- [x] Carteles y cofres (en `casa`) conservan texto y contenido.

| Ejemplo | .litematic | .schem | Captura | Defectos |
| --- | :---: | :---: | --- | --- |
| casa | ✔ | ✔ | | Paneles sin conectar y puerta contra el suelo (corregidos) |
| torre | ✔ | ✔ | | ninguno |
| castillo | ✔ | ✔ | | ninguno |
| pueblo | ✔ | ✔ | | ninguno |
| ciudad | ✔ | ✔ | | ninguno |

## Resultado (2026-12-13)

Los 10 archivos se cargaron en Minecraft Java 1.21.11 (Litematica y WorldEdit).
La primera pasada encontró dos defectos, ambos en `casa`, y se corrigieron con
un test cada uno:

- Los paneles de cristal se veían sueltos: los ejemplos no llamaban a
  `w.connect()` (commit `99876e3`).
- La puerta daba contra un bloque del suelo: ahora está a la altura donde se
  camina, con dos escalones de entrada (commit `e00fd3a`).

Tras regenerar los archivos no se encontró ningún otro defecto. No se guardaron
capturas.

## Si hay un defecto

Añade primero una regresión en el test del crate afectado (por ejemplo
`crates/cantera-world/src/orient.rs`), corrígelo y haz un commit por defecto.

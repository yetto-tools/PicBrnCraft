# PicBrnCraft

<img src="app/assets/PicBrnCraft.png" alt="Ícono de PicBrnCraft" width="96">

Programador de microcontroladores PIC para placas **K150** y compatibles (protocolo serie P18A).
Es una alternativa a `microbrn.exe`, escrita en Rust: un solo ejecutable con ventana y línea de
comandos, más una extensión de VS Code.

## Estado

El driver USB propio para el PL2303 se probó en una placa K150 real: **programar, leer y borrar**
funcionan. Las pruebas automáticas, en cambio, se ejecutan contra un **programador simulado**;
que algo pase en el simulador no garantiza que funcione igual con otras placas o chips.

> [!WARNING]
> `program`, `erase` y `vtest` sin `--sim` actúan sobre el chip y los voltajes reales.
> Para comprobar la conexión sin encender voltajes use `cli ping`.

## Funciones

- Programar, leer, verificar, borrar y comprobar blanco.
- ROM, EEPROM, ID y fusibles de núcleos de 12, 14 y 16 bits (18F).
- Lista de chips en formato `chipdata.cid`. Incluye una lista mínima propia y puede importar
  la del software K150.
- Conexión por puerto serie, o directa por USB con un PL2303 usando WinUSB.
- Cambio del driver de Windows del adaptador desde la app (pide permisos de administrador).
- Asistentes para configurar el K150 y grabar un PIC, e indicadores de estado de la placa.
- Editor para añadir chips o corregir los de la lista base.
- Selector de chip con búsqueda y grupos por familia.
- Edición de ROM y EEPROM en el visor o en un editor de código con escritura en bloque.
- Explicación de cada fusible, con avisos sobre las opciones que suelen dar problemas.
- Análisis del firmware de la placa (`epk*.hex`) y corrección de líneas HEX impares.
- Salida en líneas JSON para integrarlo con otras herramientas.

## Descargar

En [Releases](https://github.com/yetto-tools/PicBrnCraft/releases/latest) están el instalador para Windows, la versión
portátil (`.zip`) y la extensión de VS Code (`.vsix`).

## Compilar

Requisitos: Windows, [Rust](https://rustup.rs/) y el Windows SDK (`rc.exe`, para incrustar el ícono).

```powershell
cd app
cargo build --release    # target\release\PicBrnCraft.exe
cargo test
```

## Uso

Sin argumentos se abre la ventana. La línea de comandos empieza con `cli`:

```powershell
cargo run -- cli help
cargo run -- cli ports                                   # puertos serie detectados
cargo run -- cli ping --port COM3                        # prueba de conexión, sin voltajes
cargo run -- cli program --sim --chip 16F887 archivo.hex # simulado, sin placa
cargo run -- cli program --port COM3 --chip 16F887 archivo.hex
```

La configuración y la lista de chips se guardan en `%APPDATA%\PicBrnCraft`.

## Extensión de VS Code

Permite programar y verificar un `.hex` desde el editor. La instalación se explica en
[app/vscode-extension/README.md](app/vscode-extension/README.md).

## Limitaciones conocidas

- En los 16F88x (`bit14_B`) el firmware de la placa nunca escribe la segunda palabra de
  configuración (`0x2008`). La aplicación solo avisa.
- Algunos detalles del protocolo son estimaciones. Están marcados en
  [app/MECHANICS.md](app/MECHANICS.md).

## Estructura

| Ruta | Contenido |
|---|---|
| `app/src/ops.rs` | Secuencia de cada operación (la usan la ventana y la CLI) |
| `app/src/protocol.rs` | Protocolo P18A |
| `app/src/sim.rs` | Programador simulado |
| `app/src/gui.rs`, `app/src/cli.rs` | Ventana (egui) y línea de comandos |
| `app/src/pl2303.rs` | Driver USB en modo usuario para el PL2303 |
| `app/vscode-extension/` | Extensión de VS Code |
| `app/MECHANICS.md` | Cómo se dedujo el protocolo y de dónde sale cada dato |

## Origen del protocolo

El protocolo se dedujo desensamblando el firmware de la placa (`epk150.hex`) con fines de
interoperabilidad. Este repositorio no incluye el software original ni su firmware. Es un
proyecto independiente, sin relación con los fabricantes de las placas K150 ni con Prolific.

## Licencia

[MIT](LICENSE).

## Documentación y ayuda

- [Manual de usuario](wiki/Manual-de-usuario.md)
- [Manual técnico](wiki/Manual-técnico.md)
- [Informar un fallo o pedir una mejora](https://github.com/yetto-tools/PicBrnCraft/issues/new/choose)

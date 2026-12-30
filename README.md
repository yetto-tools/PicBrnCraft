# PicBrnCraft

<img src="app/assets/PicBrnCraft.png" alt="Ícono de PicBrnCraft" width="96">

Programador de microcontroladores PIC para placas **K150** y compatibles (protocolo serie P18A) y, para algunos
chips, para el **PICkit 3** sin necesidad de MPLAB. Es una alternativa a `microbrn.exe`, escrita en Rust: un solo ejecutable con ventana y línea de
comandos, más una extensión de VS Code.

![Ventana principal de PicBrnCraft con un programa cargado para el 16F887](wiki/img/principal.png)

## Capturas

Las capturas son de la versión 0.6.6 en **modo simulador** (las del PICkit 3, de la 0.6.0, sin operar sobre ningún chip).

| Conexión ICSP | Selector de chip con favoritos |
|---|---|
| ![Conector ICSP de la placa y patas del 16F887, con los avisos antes de conectar](wiki/img/icsp.png) | ![Selector de chip con el grupo Favoritos y las familias de PIC](wiki/img/selector-chip.png) |

| Configuración y fusibles | Editar fusibles |
|---|---|
| ![Pestaña Configuración con la tabla de bits de cada chip](wiki/img/configuracion.png) | ![Ventana Editar fusibles con avisos sobre las opciones problemáticas](wiki/img/fusibles.png) |

| PICkit 3: base ZIF y jumpers | PICkit 3: cable ICSP |
|---|---|
| ![16F1829 en la base ZIF del PICkit 3, con los jumpers J1 a J3](wiki/img/pickit3-zif.png) | ![Conexión ICSP del 16F1829 con el PICkit 3](wiki/img/pickit3-icsp.png) |

| Dónde va el PIC en el zócalo | Al arrancar |
|---|---|
| ![Posición de un PIC de 18 pines en el zócalo](wiki/img/zocalo-16F628A.png) | ![Pantalla de bienvenida de PicBrnCraft](wiki/img/splash.png) |

Hay más en la [guía visual](wiki/Guía-visual.md).

## Estado

Probado a mano en una placa K150 real, con el PL2303 por USB directo (driver propio), en cuatro chips:
**PIC16F887, PIC16F876A, PIC16F628A y PIC12F675**. En ellos funcionaron **programar, verificar, leer, borrar y
ajustar los fusibles**. Es una sola placa y una sola persona probando; otras placas y otros chips
no tienen una comprobación registrada. En el 16F887 se usa la secuencia `VccVpp1`; `Vpp1Vcc` no se ha probado.

Con el **PICkit 3** se probó en placa el **18F45K22** y el **18F4550** (leer y programar; en el 18F45K22 también borrar y
la EEPROM), el **16F887** (leer, borrar y programar, en la versión 0.5) y el **16F1829** (en la 0.6.0). Los dos 16F no se
han repetido después. El **12F675** solo se leyó. El resto de chips que admite está sin probar y la app pide
confirmación antes de borrarlos o programarlos.

Las pruebas automáticas, en cambio, se ejecutan contra un **programador simulado**; que algo pase en el
simulador no garantiza que funcione igual con otras placas o chips.

> [!WARNING]
> `program`, `erase` y `vtest` sin `--sim` actúan sobre el chip y los voltajes reales.
> Para comprobar la conexión sin encender voltajes use `cli ping`.

## Funciones

- Programar, leer, verificar, borrar y comprobar blanco, con aviso al terminar de grabar o borrar.
- PICkit 3 en modo MPLAB, sin MPLAB ni cambiar su firmware, con el dibujo de la base ZIF, los jumpers y el cable ICSP.
- ROM, EEPROM, ID y fusibles de núcleos de 12, 14 y 16 bits (18F).
- Importar chips desde los paquetes `.atpack` de Microchip (**Chip › Importar chip desde .atpack**), para la K150,
  el PICkit 3 o ambos según lo que admita cada chip.
- Lista de chips en formato `chipdata.cid`. Incluye una lista mínima propia y puede importar
  la del software K150. Aplica las correcciones y los chips nuevos de la revisión V2 de esa lista (2008).
- Conexión por puerto serie, o directa por USB con un PL2303 usando el driver del sistema.
- Cambio del driver de Windows del adaptador desde la app (pide permisos de administrador).
- Asistentes para configurar el K150 y grabar un PIC, e indicadores de estado de la placa.
- Editor para añadir chips o corregir los de la lista base.
- Selector de chip con búsqueda, grupos por familia y **favoritos** (★).
- Vista **Conexión ICSP**: el conector de la placa, el color de cada cable y la pata del PIC donde va.
- Edición de ROM y EEPROM en el visor o en un editor de código con escritura en bloque.
- Tabla de bits de configuración de cada chip, con los textos del paquete DFP de Microchip, y explicación de cada
  fusible con avisos sobre las opciones que suelen dar problemas.
- Análisis del firmware de la placa (`epk*.hex`) y corrección de líneas HEX impares.
- Salida en líneas JSON para integrarlo con otras herramientas.

## Descargar

En [Releases](https://github.com/yetto-tools/PicBrnCraft/releases/latest) están el instalador y la versión portátil
de Windows, el paquete Linux (`.tar.gz`) y la extensión de VS Code (`.vsix`).

Desde la versión 0.6.5, la app avisa al abrir si hay una nueva (**Ayuda › Buscar actualizaciones**; se puede
desactivar) y la instalada en Windows se actualiza sola al aceptarlo. La extensión de VS Code se actualiza instalando el
`.vsix` nuevo.

La extensión incluye el programa; se instala desde una terminal (con doble clic se abre el instalador de Visual Studio):

```powershell
code --install-extension picbrncraft-x.y.z.vsix
```

## Compilar

En Windows se necesita [Rust](https://rustup.rs/) y el Windows SDK (`rc.exe`, para incrustar el ícono). En Linux se
necesitan Rust, `pkg-config`, `libudev-dev` y las bibliotecas de ventana de X11/Wayland.

```powershell
cd app
cargo build --release    # target\release\PicBrnCraft.exe
cargo test
```

En Linux:

```bash
cd app
cargo build --release    # target/release/PicBrnCraft
cargo test
```

Para usar el PL2303 en modo USB directo, instale la regla
[`app/packaging/linux/99-picbrncraft.rules`](app/packaging/linux/99-picbrncraft.rules) en `/etc/udev/rules.d/`, ejecute
`sudo udevadm control --reload-rules && sudo udevadm trigger` y reconecte la placa. El modo puerto serie normalmente
usa `/dev/ttyUSB0`.

## Uso

Sin argumentos se abre la ventana. La línea de comandos empieza con `cli`:

```powershell
cargo run -- cli help
cargo run -- cli ports                                   # puertos serie detectados
cargo run -- cli ping --port COM3                        # prueba de conexión, sin voltajes
cargo run -- cli program --sim --chip 16F887 archivo.hex # simulado, sin placa
cargo run -- cli program --port COM3 --chip 16F887 archivo.hex
cargo run -- cli read --pk3 --pk3-power --chip 16F887 leido.hex   # con un PICkit 3
```

La configuración y la lista de chips se guardan en `%APPDATA%\PicBrnCraft` en Windows y en `$HOME/PicBrnCraft` en Linux.

## Extensión de VS Code

Programa, verifica, lee y borra desde el editor, muestra los fusibles del chip en una tabla y es la que usa
[PyxPic](https://github.com/yetto-tools/PyxPic) para grabar. Detalles en
[app/vscode-extension/README.md](app/vscode-extension/README.md).

## Limitaciones conocidas

- **ICSP sin confirmar en la placa:** el orden del conector se leyó de la serigrafía de una K150 y las patas de cada
  PIC se escribieron a mano desde las hojas de datos. No está confirmado qué línea de VPP llega al conector: mídala
  antes de la primera grabación, como indica la propia ventana.
- En los 16F88x (`bit14_B`) el firmware de la placa nunca escribe la segunda palabra de
  configuración (`0x2008`: BOR4V y protección de escritura de la Flash). La pestaña Configuración la muestra como solo
  lectura y, si lo cargado pide un valor distinto del del borrado (`3FFF`), la ventana pregunta antes de programar.
  La línea de comandos solo avisa.
- **PICkit 3:** solo lee y verifica los PIC16F que se programan como el 16F887 y el 16F1829, y solo borra y programa
  esos dos. No graba el ID ni programa en LVP. PicBrnCraft le carga el firmware de la familia del chip (se importa una vez desde `PICKIT3.jar`, de MPLAB X).
  Un programa que escribe la EEPROM al arrancar puede hacer fallar la grabación (con MPLAB pasa igual).
- Algunos detalles del protocolo son estimaciones. Están marcados en
  [app/MECHANICS.md](app/MECHANICS.md).

## Estructura

| Ruta | Contenido |
|---|---|
| `app/src/ops.rs` | Secuencia de cada operación (la usan la ventana y la CLI) |
| `app/src/protocol.rs` | Protocolo P18A |
| `app/src/sim.rs` | Programador simulado |
| `app/src/pk3.rs`, `app/src/pk3_device.rs` | PICkit 3 y datos de cada chip desde el DFP |
| `app/src/configbits.rs` | Tabla de bits de configuración |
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

# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Qué es

**PicBrnCraft** (antes Forja y K150 Studio): programador de microcontroladores PIC para placas K150 y compatibles (protocolo serie P18A). Reemplaza al antiguo `microbrn.exe`. Un solo binario Rust (egui/eframe) con ventana y CLI, más una extensión de VS Code. Código y comentarios van en **español**; los mensajes a la persona usuaria, en **español (es-GT, el principal) e inglés (en-US)**.

## Idiomas

- Todo texto visible va con `t!("español", "english")` o `tf!` (como `format!`), definidos en `i18n.rs`. Cuidado con la lógica que mira el texto de un error (ping en `gui.rs`, color del informe de firmware): tiene que reconocer los dos idiomas. Los grupos del selector (`favorites::OWN`, «Otros») son claves en español; solo se traduce lo que se muestra.
- Orden: `PICBRNCRAFT_LANG=es|en` › menú «Idioma · Language» (`%APPDATA%\PicBrnCraft\idioma.txt`) › idioma de Windows (si no es inglés, español). Las pruebas corren en español.
- Idiomas extra sin recompilar: archivos `.json` (`code`, `name`, `texts` = español → traducción) en `lang\` junto al .exe y en `%APPDATA%\PicBrnCraft\idiomas\` (`i18n::Pack`, menú de idioma y `PICBRNCRAFT_LANG=<code>`; ver `wiki/Idiomas.md`). Lo que falta sale en inglés. `build.rs` saca todos los `t!`/`tf!` del código a `strings.json` (`cli lang-template CODE [NOMBRE]` lo imprime): **`t!`/`tf!` deben llevar dos literales de texto** (no `concat!` ni constantes) o no entran en la plantilla. `tf!` pasa sus argumentos tal cual a `format!`; las capturas en línea (`{e}`) llevan además `e = e` para que la macro lea el valor, y un paquete solo rellena `{}`, `{0}` y `{nombre}` (sin formatos como `{:04X}`). Los textos largos (`HELP`, `notes`, `driver-guide`) y la extensión no se traducen por paquete. Los nombres de fusibles que vienen de `chips.cid` se muestran con `i18n::label`.
- Extensión: mensajes con `t()` de `i18n.js`; menús y ajustes en `package.nls.json` (inglés, la base que VS Code usa en inglés y otros idiomas) y `package.nls.es.json`. Le pasa `PICBRNCRAFT_LANG` a la CLI.

## Comandos

```powershell
cargo build --release                    # target\release\PicBrnCraft.exe
cargo run                                # abre la ventana
cargo run -- --screenshot shots\now.png  # dibuja, guarda captura y sale
cargo test
cargo test program_and_read_back         # un solo test (filtro por nombre)
cargo clippy

# CLI contra el programador simulado (no necesita placa)
cargo run -- cli program --sim --chip 16F887 archivo.hex
cargo run -- cli help
```

La extensión (`vscode-extension/`) es JavaScript plano sin build ni dependencias; su README explica cómo instalarla. El `.vsix` lleva `bin/PicBrnCraft.exe` (lo copia `installer/package.ps1`). `pyxpic.js` es la integración con PyxPic: la extensión de PyxPic (repo aparte, `vscode-pyxpic/k150.js`) llama a `k150.programPyxPic`, `verify`, `read`, `erase`, etc. con `(uri, { hex, chip })`, así que esas firmas son un contrato; se prueba con `node --test vscode-extension/test/pyxpic.test.js`. La tabla de «Ver fusibles» es `fuses.js` (`test/fuses.test.js`).

## Restricciones

- **No ejecutar el `microbrn.exe` original**, y cambiar archivos solo dentro de esta carpeta (`app/`). Las carpetas hermanas (`../investigation.cany`, `../checks`, etc.) son del análisis previo.
- No hay forma de confirmar en el código el comportamiento sin placa: lo probado es contra `sim.rs`. No presentar como verificado en hardware algo que solo pasó en el simulador.
- `Op::Program`, `Erase`, `VoltageTest` y `WriteCal` sin `--sim` actúan sobre el chip y los voltajes reales. La persona usuaria tiene un solo 16F887: no lanzar operaciones contra la placa sin pedirlo.
- El `ping` (`cli ping`) es la única prueba de conexión que no enciende voltajes.
- La CLI solo simula con `--sim`: el ajuste `simulate` guardado desde la ventana **no** le afecta. Sin `--port` usa el puerto guardado, o USB directo si está guardado `usb_direct`.

## Arquitectura

```
gui.rs ─┐
        ├─> ops::run(Connection, Chip, Op, Reporter) ─> protocol::K150<L: Link> ─┬─ SerialLink (puerto COM)
cli.rs ─┘                                                                       ├─ pl2303::Pl2303Link (USB/WinUSB)
   ▲                                                                            └─ sim::SimLink
vscode-extension (spawn `PicBrnCraft cli … --json`)
```

- `ops.rs` es la única capa con la secuencia de cada operación (reset → comando 3 → Vpp → operación → apagar → salir). Ventana y CLI solo construyen un `Op` e implementan `Reporter`; la lógica nueva va aquí para que ambas la tengan. Los voltajes se apagan aunque la operación falle.
- `protocol.rs` traduce cada comando del firmware a bytes. `sim.rs` responde byte a byte como el firmware: **un cambio en el protocolo exige el cambio equivalente en el simulador**, o los tests dejan de significar algo.
- `chipdb.rs` parsea el formato `chipdata.cid`. El `Chip` resultante gobierna todo: familia (12/14/16 bits), los 11 bytes de inicialización, fusibles (la máscara de cada lista se deduce de las diferencias entre sus opciones).
- `hexfile.rs` convierte entre Intel HEX (`ByteMap`) y la memoria del chip (`Image`); las direcciones de ID, fusibles y EEPROM dependen de la familia.
- `firmware.rs` analiza el firmware de la propia placa (`epk*.hex`) y corrige líneas HEX impares (equivalente a `fixhex2`).
- `status.rs` alimenta la franja de indicadores de la ventana: un hilo (`gui::spawn_probe`) enumera cada 2 s puertos y USB (pasivo) y obtiene el driver de Windows con su versión (servicio de `nusb` → registro `Services\<svc>\ImagePath` → `FileVersion` del `.sys`). "Conectado y listo" se pone en verde solo cuando una operación o `Op::Ping` devuelve el firmware de la placa; al aparecer el adaptador se hace un ping automático (ajuste `auto_check`). Último HEX cargado y última grabación quedan en `Settings` (`last_loaded`, `last_programmed`); la CLI también anota las grabaciones reales.
- `gui/wizard.rs` (submódulo de `gui`, usa sus campos privados) tiene los **asistentes** para usuarios finales: *Configurar el K150* (conectar → driver/conexión → ping → listo; se abre solo mientras `Settings::wizard_done` sea falso) , *Grabar un PIC* (chip → HEX → colocar el chip con el dibujo del zócalo → `Op::Program`) y *Driver y conexión* (estado → elegir COM / USB directo / simulador → instala el driver si hace falta con `begin_driver_install`, aplica la conexión y hace ping → listo). La tarjeta "Driver" de la franja solo muestra el driver, la conexión y si cuadran (`App::driver_status`), con el botón «Cambiar…/Corregir…» que abre este asistente. No tienen lógica propia: llaman a `start`, `use_com_port`, `load_hex`, etc. Botón "Asistente" en la barra izquierda y Ayuda › Asistentes. `PICBRNCRAFT_WIZARD=setup|burn` abre uno al iniciar (útil con `--screenshot`). La fuente por defecto de egui no tiene "→": usar "›".
- Selector de chip (`App::chip_select_popup`): **no** usar `egui::ComboBox` (se cerraba al hacer clic en la búsqueda). Es un `egui::Area` propio abierto por `chip_popup`, que se cierra al elegir, con Escape o con un clic fuera de su rectángulo y del botón. Grupos plegables por `Chip::family_group()` (propios primero, luego 10F, 12C, 12CE, 12F, 16C, 16F, 18F), ocultos (INCLUDE=N) en gris y filtrables. `PICBRNCRAFT_WIZARD=chips` lo abre al iniciar. «✏ Editar» abre `ChipEditor::new(chip, false)`: en un chip de la lista base (también oculto) se guarda como versión propia con el mismo nombre, que lo reemplaza; «Quitar cambios» la borra y vuelve el original.
- Favoritos (`favorites.rs`): estrella a la derecha de cada fila del selector; salen primero en «★ Favoritos» y también en su familia. Se guardan en `%APPDATA%\PicBrnCraft\favoritos.txt`, no en `config.json`, porque una versión anterior lo reescribe sin los campos que no conoce. `favorites::groups` arma los grupos. En capturas, `PICBRNCRAFT_FAVS=16F887,16F628A` los simula, `PICBRNCRAFT_CLICK="x,y;=texto;<3"` hace clics, escribe y borra, y no se guarda nada en ese archivo. La lista necesita `min_scrolled_height` (el `Area` solo ofrece el alto del cuadro anterior y, si no, se queda encogida tras una búsqueda); al buscar, los grupos usan los favoritos de cuando se escribió (`favs_search`) para que marcar no mueva los resultados. Probarla siempre buscando, marcando y borrando, no solo recién abierta.
- Visor de memoria: interruptor 🔒 Solo lectura (RO) / ✏ Edición (RW) (`App::ro_rw_toggle`, campo `edit_hex`). Doble clic en el visor (o «📝 Editor de código…») abre `gui/code_editor.rs`, modal con tablas ROM y EEPROM editables sobre una copia (como el «Code Editor» de MicroBrn); «Aceptar» valida todo y aplica. Los valores cambiados a mano quedan en `edited_rom`/`edited_ee` y se pintan en naranja (`EDITED`); `clear_edits()` los borra cada vez que se reemplaza `self.image`. `PICBRNCRAFT_WIZARD=code` abre el editor al iniciar.
- Edición rápida: en RW el visor edita en la misma celda (`gui/inline_edit.rs`: `mem_cell`, `finish_cell`, `start_cell`, `follow_cell`); al completar los dígitos guarda y salta a la siguiente; Enter/Tab siguiente, Shift+Tab anterior, ↑/↓ fila, Escape cancela; toma esas teclas con `consume_key` antes que el `TextEdit`. El editor de código hace lo mismo por filas (`edit_field`: selecciona el texto al enfocar para escribir encima) y tiene «Escribir en bloque» (`CodeEditor::write_bulk`: valores seguidos desde una dirección). Ya no existe la ventanita «Editar valor».
- `fusehelp.rs`: explicación de cada fusible por nombre (qué afecta, para qué, riesgos) y avisos por opción (`option_warning`: MCLR desactivado, LVP, protección, watchdog, DEBUG, oscilador). Se muestran como ℹ/⚠ con tooltip en «Editar fusibles» y en la pestaña Configuración. Clic en ℹ (`App::fuse_info_button`) abre `gui/fuse_info.rs`: modal con todo el texto, `recommendation`, palabra/dirección/bits del fusible y sus opciones con valor, aviso y «Usar esta opción» (cambia `image.fuses` y `sync_fuse_text`). `PICBRNCRAFT_WIZARD=fuse` lo abre al iniciar (`PICBRNCRAFT_FUSE=OSC` elige la lista y `PICBRNCRAFT_CHIP=16F628A` el chip, sin guardarlo). Dos columnas (texto | todas las opciones) para que las 8 opciones de oscilador se vean sin desplazar; **no** poner `ui.separator()` entre las columnas de `horizontal_top` dentro del `Modal`: crece sin fin. `option_meaning` explica cada modo (RCCLK, IRCIO, EXTCLK...) y también se muestra al pasar el ratón por el desplegable de «Editar fusibles». La lista de opciones de cada chip sale tal cual de `chips.cid` (la 16F876A solo tiene RC/HS/XT/LP según su hoja de datos).
- ICSP: `icsp.rs` tiene el orden del conector (leído en la foto de la placa) y las patas de cada PIC por nombre exacto; un chip fuera de la tabla se marca como supuesto (`known = false`) o se queda sin pines, nunca con pines inventados. `gui/icsp_view.rs` dibuja la ventana «Conexión ICSP» (botón ICSP, Opciones, asistente) y el conector del panel; `gui/icsp_board.rs` dibuja el extremo de la placa y la miniatura con las coordenadas de las fotos; PGM se dibuja aparte con su 10 k a GND. `PICBRNCRAFT_SIZE=900x600` fija el tamaño de una captura. El modo ICSP **no** cambia las órdenes a la placa, y está sin confirmar si el VPP del conector es VPP1 o VPP2. `PICBRNCRAFT_WIZARD=icsp` la abre al iniciar; `PICBRNCRAFT_CHIP` vale para cualquier ventana.
- Tamaños de ventana: mínimo 900×600. Las tarjetas de la franja (`indicators`) reparten el ancho en partes fijas y cortan con «…» (texto completo en la ayuda); el visor usa rótulos cortos por debajo de 660 px y 8 bytes de EEPROM por fila por debajo de 590; las ventanas con ancho o alto fijo se limitan con `ctx.screen_rect()`. Revisar con `PICBRNCRAFT_WIZARD=long|config|eeprom|fuses|editor|power` y `PICBRNCRAFT_SIZE=900x600` (`long` pone textos largos solo en capturas). `PICBRNCRAFT_PROGRESS=0.4` pone la barra de avance (`progress_bar`, dibujada a mano: blanca con «0 %» en reposo, se rellena solo con avance) en ese valor, solo en capturas.
- `chip_editor.rs` es la ventana de **chips propios** (Opciones → Chips propios, o los botones bajo el selector de chip): crea un chip vacío o copiando otro, valida los campos y las líneas `LISTn FUSEm` y guarda en `%APPDATA%\PicBrnCraft\user_chips.cid` (`chipdb::save_user`). `cli::load_chips` une la lista base con esos chips (`chipdb::merge`: los propios reemplazan a los de igual nombre y llevan `user = true`, que la ventana muestra con ✏; la ★ es de los favoritos).
- `drvinstall.rs` permite elegir el driver de Windows del adaptador desde la tarjeta "Driver en uso": lista los `oem*.inf` de `%SystemRoot%\INF` que nombran su VID/PID (en esta PC solo `oem121.inf`, Prolific Ser2pl 3.3.11.152) más WinUSB (INF generado en `%APPDATA%\PicBrnCraft\winusb`, sin catálogo firmado: Windows puede rechazarlo). Instala con `UpdateDriverForPlugAndPlayDevicesW`; como requiere administrador, la ventana relanza `PicBrnCraft cli driver-install --hwid … --inf … --result …` con `runas` y lee el resultado. **Cambia el sistema**: no ejecutarlo sin que la persona lo pida (ni en pruebas).
- `splash.rs`: pantalla de bienvenida en una ventana Win32 propia (sin bordes, centrada, encima de todo), creada en su hilo antes que egui. Se cierra con la ventana principal ya dibujada y al menos 2,5 s después, o con un clic. No sale con `--screenshot`; con `PICBRNCRAFT_WIZARD=splash` se queda fija. `main.rs` usa `windows_subsystem = "windows"` también en debug, para que no se abra una consola.
- `icon.rs` dibuja el ícono por código (sin dependencias). Lo usan la ventana (`with_icon`) y `build.rs`, que lo incluye con `#[path]`, arma un `.ico` de 16–256 px y lo incrusta en el `.exe` con `embed-resource` (necesita `rc.exe` del Windows SDK). `cli make-icon archivo.png` lo guarda como PNG (así se generaron `assets/PicBrnCraft.png` y `vscode-extension/icon.png`).
- `main.rs` declara los módulos; no hay `lib.rs`, los tests son `#[cfg(test)]` dentro de cada módulo y usan `chipdb::builtin()`.

### Contrato CLI ↔ extensión

Con `--json`, stdout lleva una línea JSON por evento: `progress`, `log` y un `result` final con `ok`/`message`. `extension.js` depende de esos nombres de campo y de las opciones de `cli.rs`; al cambiar uno, actualizar el otro y las claves `k150.*` de `package.json` (el prefijo `k150` se conserva aunque el programa se llame PicBrnCraft). `help`, `notes` y `driver-guide` imprimen texto plano aun con `--json`.

Antes de borrar o programar, `ops::check_chip_id` compara el ID del chip con el elegido (como MicroBrn) y, si no coincide, se detiene sin tocarlo y avisa por `Reporter::id_mismatch`. La ventana lo pregunta (`gui/chip_id.rs`) y repite con `check_id: false` (`ProgramOptions` / `Op::Erase`); la CLI pide `--accept-id` (JSON: `needs_id`, `chip_id`, `looks_like`) y la extensión pregunta y reintenta.

### Datos en disco

Todo en `%APPDATA%\PicBrnCraft`: `config.json` y `chips.cid` (la primera vez se copian de `%APPDATA%\Forja` o, si no, de `%APPDATA%\k150-studio`). La lista de chips se resuelve en `cli::load_chips` (también la usa la ventana): `--cid` → lista propia → importación única de un `chipdata.cid` encontrado → lista incluida (`builtin_chips.rs`, pocos chips). Ejecutar la app o la CLI puede por tanto crear o escribir esos archivos.

## Fuentes de las reglas del protocolo

`microbrn.exe` está empaquetado, así que el protocolo se dedujo desensamblando el firmware `epk150.hex`. Antes de cambiar bytes, tiempos o secuencias, leer `MECHANICS.md`: da la dirección de firmware de cada dato y marca los **estimados** (p. ej. línea DTR de reinicio, orden de los núcleos 0–2 de 18F, bit 4 de banderas). Mantener `MECHANICS.md` y `mechanics.json` al día cuando cambie un valor.

Antes de cambiar una secuencia de `ops.rs`, mirar también `MICROBRN.md`: qué hacía MicroBrn (de su descompilación) y qué pide la especificación de programación de Microchip para cada chip, con las diferencias ya encontradas. Si MicroBrn y Microchip no coinciden, manda Microchip.

Limitación del firmware relevante al 16F88x: con `bit14_B` nunca se escribe CONFIG2 (0x2008). La app la trata como **solo informativa**: `Image::config2` (del HEX o leída del chip, solo 16F882..887) no es un fusible, no entra en `fuse_count` ni se compara al verificar. Después de Leer también se muestra la calibración de fábrica 0x2009 (`Image::cal2009`, solo lectura). La pestaña Configuración la muestra decodificada (`Chip::config2_text`: BOR4V y WRT; el rango protegido solo está comprobado en 16F886/887) y `gui/config2.rs` pide confirmar antes de programar si lo cargado pide un CONFIG2 distinto del valor del borrado (`config2_is_default`: bits 10, 9 y 8 en 1). La CLI no puede preguntar: sin `--accept-config2` se niega a programar (JSON: `needs_config2`, `config2`) y la extensión de VS Code pregunta y reintenta con esa opción. Capturas: `PICBRNCRAFT_CONFIG2=3EFF` y `PICBRNCRAFT_WIZARD=config2`. `notes.rs` contiene la explicación que ve la persona usuaria (Ayuda → Notas).

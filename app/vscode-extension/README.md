# PicBrnCraft para VS Code

Programa PIC desde VS Code con una placa K150 o, para algunos chips, con un PICkit 3. La compatibilidad depende del chip, del firmware de la placa y de la operación; no se ha comprobado para todas las familias.
La extensión llama a `PicBrnCraft cli`, el mismo motor que la app de escritorio PicBrnCraft.
No necesita MicroBrn: PicBrnCraft usa su propia lista de chips.

## Instalar

Descargue el `.vsix` de [Releases](https://github.com/yetto-tools/PicBrnCraft/releases/latest) e instálelo desde una terminal (no con doble clic, que abre el instalador de Visual Studio):

```powershell
code --install-extension picbrncraft-x.y.z.vsix
```

La extensión incluye `PicBrnCraft.exe` (Windows x64): no hace falta instalar el programa aparte. Para usar otro ejecutable, ajuste `k150.executablePath`.

## PICkit 3

Active `k150.pickit3` para usar un PICkit 3 en modo MPLAB (sin MPLAB instalado) en lugar de la K150. `k150.pickit3Power`
hace que alimente el circuito y `k150.pickit3Volts` elige el VDD (`0` = el nominal del chip). Lee y verifica los PIC16F
que se programan como el 16F887 y el 16F1829; borra y programa solo esos dos.

El soporte de PICkit 3 todavía no equivale a todas las funciones ni a todos los dispositivos de MPLAB IPE. Antes de borrar o programar otro modelo, compruebe las restricciones que muestra la aplicación. Con el K150, la segunda palabra de configuración del PIC16F887 no se puede escribir con el firmware K150 analizado; revise el aviso de la aplicación antes de programar.

## Con PyxPic

PyxPic (0.1.35 o posterior) usa esta extensión para su sección **Grabador K150** y su botón **Compilar y grabar**: le pasa el `.hex` y el PIC del programa. Grabar y borrar piden confirmación.

## Uso

- Barra de estado: chip y puerto; clic para programar.
- Paleta de comandos: `PicBrnCraft: Programar`, `Verificar`, `Leer`, `Borrar`, `Comprobar si está en blanco`, `Leer ID`, `Elegir chip`, `Elegir puerto serie`, `Ver fusibles` (abre una pestaña con la tabla de fusibles y opciones), `Prueba de voltajes`.
- Clic derecho sobre un `.hex` en el explorador: Programar / Verificar.
- Si el archivo abierto es un `.asm` o `.c`, se usa el `.hex` del mismo nombre.

## Grabar, grabar y compilar, y fusibles

- **Grabar** (`PicBrnCraft: Grabar`, botón ⚡ de la barra de estado y del editor): graba el `.hex` ya compilado del archivo activo (`.py`, `.bas`, `.c`, `.asm` o el propio `.hex`). No compila.
- **Grabar y compilar** (botón 🛠): compila con PyxPic y graba el resultado. Necesita la extensión PyxPic IDE, que es la que compila; sin ella el botón no aparece.
- **Fusibles** (`PicBrnCraft: Configurar los fusibles del chip`, o el botón «Configurar fusibles…» del aviso de grabar): se elige cada fusible del chip y se guarda en el proyecto, en `.vscode/settings.json` (`k150.fuses`, por chip, p. ej. `{ "12F675": "31C4" }`). Al grabar y verificar esas palabras mandan sobre las del HEX (`--fuses` en la CLI); sin nada guardado se usan las del HEX. La lista parte de los valores del chip recién borrado.

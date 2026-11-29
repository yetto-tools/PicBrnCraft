# PicBrnCraft para VS Code

Programa PIC (16F887 y todas las familias del K150) con una placa K150 desde VS Code.
La extensión llama a `PicBrnCraft cli`, el mismo motor que la app de escritorio PicBrnCraft.
No necesita MicroBrn: PicBrnCraft usa su propia lista de chips.

## Instalar

1. Instale PicBrnCraft con el instalador de [Releases](https://github.com/yetto-tools/PicBrnCraft/releases/latest), dejando marcada la opción del `PATH`. Con la versión portátil o compilada a mano, ajuste `k150.executablePath` a la ruta de `PicBrnCraft.exe`.
2. Descargue el `.vsix` de la misma página e instálelo: `code --install-extension picbrncraft-x.y.z.vsix`.

## Uso

- Barra de estado: chip y puerto; clic para programar.
- Paleta de comandos: `PicBrnCraft: Programar`, `Verificar`, `Leer`, `Borrar`, `Comprobar si está en blanco`, `Leer ID`, `Elegir chip`, `Elegir puerto serie`, `Ver fusibles`, `Prueba de voltajes`.
- Clic derecho sobre un `.hex` en el explorador: Programar / Verificar.
- Si el archivo abierto es un `.asm` o `.c`, se usa el `.hex` del mismo nombre.

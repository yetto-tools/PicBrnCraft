# PicBrnCraft para VS Code

Programa PIC (16F887 y todas las familias del K150) con una placa K150 desde VS Code.
La extensión llama a `PicBrnCraft cli`, el mismo motor que la app de escritorio PicBrnCraft.
No necesita MicroBrn: PicBrnCraft usa su propia lista de chips.

## Instalar

1. Compile la app: `cargo build --release` en la carpeta de la app. El programa queda en `target/release/PicBrnCraft.exe`.
2. En VS Code, ajuste `k150.executablePath` a esa ruta (o ponga `PicBrnCraft.exe` en el PATH).
3. Copie esta carpeta a `%USERPROFILE%\.vscode\extensions\picbrncraft`, o empaquétela con `npx @vscode/vsce package` e instale el `.vsix`.

## Uso

- Barra de estado: chip y puerto; clic para programar.
- Paleta de comandos: `PicBrnCraft: Programar`, `Verificar`, `Leer`, `Borrar`, `Comprobar si está en blanco`, `Leer ID`, `Elegir chip`, `Elegir puerto serie`, `Ver fusibles`, `Prueba de voltajes`.
- Clic derecho sobre un `.hex` en el explorador: Programar / Verificar.
- Si el archivo abierto es un `.asm` o `.c`, se usa el `.hex` del mismo nombre.

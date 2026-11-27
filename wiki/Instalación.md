# Instalación

## Descargar

En [Releases](https://github.com/yetto-tools/PicBrnCraft/releases), cuando haya una versión publicada, descargue el `.zip`, descomprímalo y abra `PicBrnCraft.exe`. El ejecutable no lleva firma digital, así que Windows puede mostrar un aviso.

## Compilar desde el código

Instale [Rust](https://rustup.rs/) y el Windows SDK, y ejecute:

```powershell
git clone https://github.com/yetto-tools/PicBrnCraft.git
cd PicBrnCraft\app
cargo build --release
```

El programa queda en `target\release\PicBrnCraft.exe`. Cierre el programa antes de volver a compilar.

Los ajustes y las listas de chips se guardan en `%APPDATA%\PicBrnCraft`.

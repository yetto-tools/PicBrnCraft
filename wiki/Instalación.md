# Instalación

## Descargar

En [Releases](https://github.com/yetto-tools/PicBrnCraft/releases/latest) elija:

| Archivo | Para qué |
|---|---|
| `PicBrnCraft-x.y.z-setup.exe` | Instalador. Crea el acceso en el menú Inicio y, si quiere, añade el programa al `PATH`. No pide administrador si instala solo para su usuario. |
| `PicBrnCraft-x.y.z-windows.zip` | Versión portátil: descomprima y abra `PicBrnCraft.exe`. |
| `picbrncraft-x.y.z.vsix` | Extensión de VS Code con el programa incluido: `code --install-extension picbrncraft-x.y.z.vsix`. No la abra con doble clic. |
| `SHA256SUMS.txt` | Sumas para comprobar las descargas. |

Si ya hay una versión instalada, el instalador la muestra y pregunta:

- **Actualizar y conservar lo existente** (recomendado).
- **Instalación limpia:** quita las versiones anteriores y conserva sus ajustes y chips propios.
- **Empezar de cero:** además mueve sus ajustes y chips a `%APPDATA%\PicBrnCraft.respaldo-fecha`. No borra nada.

Ni el instalador ni el ejecutable llevan firma digital, así que Windows puede mostrar un aviso.

## Compilar desde el código

Instale [Rust](https://rustup.rs/) y el Windows SDK, y ejecute:

```powershell
git clone https://github.com/yetto-tools/PicBrnCraft.git
cd PicBrnCraft\app
cargo build --release
```

El programa queda en `target\release\PicBrnCraft.exe`. Cierre el programa antes de volver a compilar.

Los ajustes y las listas de chips se guardan en `%APPDATA%\PicBrnCraft`.

## Actualizar

Desde la 0.6.5 la app avisa al abrir si hay una versión nueva (**Ayuda › Buscar actualizaciones**; se puede desactivar). La instalada en Windows la descarga, comprueba su SHA-256 y abre el instalador. La portátil, Linux y la extensión de VS Code se actualizan descargando la nueva desde Releases.

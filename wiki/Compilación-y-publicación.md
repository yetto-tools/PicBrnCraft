# Compilación y publicación

En `app/`:

```powershell
cargo build --release
cargo run
cargo run -- --screenshot shots\now.png
cargo test
cargo clippy
cargo run -- cli program --sim --chip 16F887 archivo.hex
```

`build.rs` incrusta el ícono con `rc.exe` (Windows SDK). `PICBRNCRAFT_WIZARD=setup|burn` abre un asistente.

## Integración continua

`.github/workflows/ci.yml` prueba, compila y empaqueta en Windows en cada push a `main` que toque `app/`, `README.md`, `LICENSE` o los workflows, y en cada pull request. El instalador, el `.zip`, el `.vsix` y las sumas se descargan desde la ejecución (**Actions › CI › Artifacts**).

El CI comprueba también el formato (`cargo fmt --check`) e instala y desinstala el instalador, para el usuario y para todos los usuarios.

La extensión se prueba además dentro de un VS Code real, con el programador simulado (no corre en el CI):

```powershell
cargo build --release
cd vscode-extension
npm run test:vscode
```

## Empaquetar en el equipo

Con PowerShell 7, [Inno Setup 6](https://jrsoftware.org/isinfo.php) y Node.js instalados, en `app/`:

```powershell
cargo build --release
./installer/package.ps1    # deja los archivos en ..\dist
```

## Publicar una versión

1. Actualice la versión en `app/Cargo.toml`, `app/Cargo.lock`, `app/build.rs` y `app/vscode-extension/package.json`.
2. Haga commit y push.
3. Cree la etiqueta con la misma versión:
   ```powershell
   git tag v0.3.0
   git push origin v0.3.0
   ```

`release.yml` publica el instalador, el `.zip`, el `.vsix` y las sumas SHA-256. Para probar sin publicar: **Actions › Release › Run workflow**.

El mismo workflow publica también el `.deb`, el `.rpm` y el `.tar.gz` de Linux.

## Paquetes Linux

Con podman o docker, desde la raíz del repositorio:

```bash
app/packaging/linux/build.sh           # compila y deja .deb, .rpm y .tar.gz en dist/
app/packaging/linux/test-packages.sh   # los instala y prueba en contenedores limpios
```

Se compila en AlmaLinux 8 para que el binario pida solo glibc 2.28. La receta es `app/packaging/linux/nfpm.yaml`;
las bibliotecas de ventana y OpenGL se cargan en tiempo de ejecución, así que sus dependencias se declaran ahí a mano.

## Antes de cambiar el protocolo

Lea `MECHANICS.md`, cambie `protocol.rs` y `sim.rs` a la vez y actualice `MECHANICS.md` y `mechanics.json`.

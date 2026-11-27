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

`.github/workflows/ci.yml` prueba y compila en Windows en cada push a `main` que toque `app/` y en cada pull request.

## Publicar una versión

1. Actualice la versión en `app/Cargo.toml`, `app/Cargo.lock`, `app/build.rs` y `app/vscode-extension/package.json`.
2. Haga commit y push.
3. Cree la etiqueta con la misma versión:
   ```powershell
   git tag v0.3.0
   git push origin v0.3.0
   ```

`release.yml` publica el `.zip`, el `.vsix` y las sumas SHA-256. Para probar sin publicar: **Actions › Release › Run workflow**.

## Antes de cambiar el protocolo

Lea `MECHANICS.md`, cambie `protocol.rs` y `sim.rs` a la vez y actualice `MECHANICS.md` y `mechanics.json`.

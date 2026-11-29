# Línea de comandos y VS Code

## Línea de comandos

```
PicBrnCraft cli <orden> [opciones]
```

| Orden | Qué hace |
|---|---|
| `help`, `notes`, `driver-guide` | Ayudas |
| `ports`, `usb-list`, `drivers` | Puertos, adaptadores y drivers |
| `ping` | Prueba la conexión sin voltajes |
| `chips`, `chip NOMBRE` | Lista y datos de chips |
| `info`, `erase`, `blank` (con `--chip X`) | Leer ID, borrar, comprobar blanco |
| `program`, `verify`, `read` (con `--chip X archivo.hex`) | Grabar, comparar, leer |
| `vtest --chip X` | Enciende voltajes (**sin chip**) |
| `fw-info`, `fixhex` | Firmware del programador y corrección de HEX |
| `driver-install --hwid ID --inf ARCHIVO` | Instala un driver (administrador) |

Opciones: `--port`, `--baud`, `--usb`, `--sim`, `--cid`, `--no-erase`, `--no-verify`, `--ignore-blank`, `--no-rom`, `--no-eeprom`, `--no-fuses`, `--power`, `--delay`, `--dtr-negative`, `--save-full`, `--json`.

La CLI **solo simula con `--sim`**. Sin `--port` usa lo guardado en la app. Código de salida: `0` correcto, `1` error.

```powershell
PicBrnCraft cli ping --port COM3
PicBrnCraft cli read --usb --chip 16F887 respaldo.hex
```

## Extensión de VS Code

1. Instale el `.vsix` de Releases con `code --install-extension picbrncraft-x.y.z.vsix` (no con doble clic). Incluye el programa. PyxPic 0.1.35 o posterior la usa para grabar desde su propio panel.
2. Solo para usar otro ejecutable: ajuste `k150.executablePath`.

Permite programar y verificar desde la barra de estado, la paleta de comandos o el clic derecho sobre un `.hex`. Ajustes principales: `k150.chip`, `k150.port`, `k150.usbDirect`, `k150.simulate`.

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
| `import-dfp RUTA --chip X` | Arma un chip desde un paquete DFP de Microchip (ver [[Chips propios]]) |
| `info`, `erase`, `blank` (con `--chip X`) | Leer ID, borrar, comprobar blanco |
| `program`, `verify`, `read` (con `--chip X archivo.hex`) | Grabar, comparar, leer |
| `vtest --chip X` | Enciende voltajes (**sin chip**) |
| `fw-info`, `fixhex` | Firmware del programador y corrección de HEX |
| `hex-diff A.hex B.hex --chip X` | Compara dos HEX por zonas (ROM, EEPROM, ID, fusibles); sale con código 2 si difieren. Sirve para cotejar con otro programador: ver `app/pruebas-placa/COMPARACION-PICKIT3.md` |
| `driver-install --hwid ID --inf ARCHIVO` | Instala un driver (administrador) |

Opciones: `--port`, `--baud`, `--usb`, `--sim`, `--cid`, `--no-erase`, `--no-verify`, `--ignore-blank`, `--no-rom`, `--no-eeprom`, `--no-fuses`, `--fuses`, `--accept-config2`, `--accept-id`, `--power`, `--delay`, `--dtr-negative`, `--save-full`, `--json`, `--pk3`, `--pk3-power`.

### PICkit 3 (experimental)

El K150 y el PICkit 3 conviven: en la ventana se elige en la tarjeta del programador o en *Programador → Tipo de programador*, en VS Code con los
ajustes `k150.pickit3`, `k150.pickit3Power` y `k150.pickit3Volts`, y en la línea de comandos con `--pk3`. Con el PICkit 3, el panel derecho muestra dónde va el chip en la base ZIF y los jumpers J1–J3, o el cableado ICSP.

`--pk3` usa un PICkit 3 en modo MPLAB por ICSP, sin MPLAB instalado: `ping`, `info`, `read`, `verify` y `blank` de los PIC16F que se
programan como el 16F887 y del 16F1829; `erase` y `program` solo del 16F887 y del 16F1829. El ID no se graba. Si el programa
escribe en la EEPROM al arrancar, la grabación puede fallar (con MPLAB pasa igual): el chip se ejecuta entre una orden y otra.
El PICkit 3 debe tener cargado el firmware de la familia del chip (Midrange, o Enhanced Midrange para el 16F1829): MPLAB lo
carga al hacer cualquier operación con un chip de esa familia. El 16F1829 no se puede usar con la placa K150.
`--pk3-power` alimenta el circuito (no lo use si hay otra fuente conectada) y `--pk3-volts` elige el VDD dentro de lo
que admite el chip. Los voltajes, tiempos y memorias salen del paquete de dispositivos de Microchip: se usa el que ya
haya en el equipo y, si no, `--download-pack` lo descarga (unos 6 MB, licencia Apache 2.0).

```powershell
PicBrnCraft cli read --pk3 --pk3-power --chip 16F887 salida.hex
```

- `--fuses 31C4[,xxxx]` usa esas palabras de configuración (hexadecimal) en lugar de las del HEX al programar y verificar.
- `--accept-config2`: en un 16F882..887, si el HEX pide un CONFIG2 distinto de `3FFF`, la CLI se niega a programar (el firmware de la placa no lo graba) salvo con esta opción. Con `--json` devuelve `needs_config2` y `config2`.
- `--accept-id`: antes de programar o borrar, la CLI comprueba que el ID del chip del zócalo sea el del chip elegido y, si no
  lo es, se detiene sin tocarlo y dice a qué chips corresponde ese ID. Esta opción sigue de todos modos. Con `--json` devuelve
  `needs_id`, `chip_id` y `looks_like`; la extensión de VS Code pregunta y reintenta.

La CLI **solo simula con `--sim`**. Sin `--port` usa lo guardado en la app. Código de salida: `0` correcto, `1` error.

```powershell
PicBrnCraft cli ping --port COM3
PicBrnCraft cli read --usb --chip 16F887 respaldo.hex
```

## Extensión de VS Code

1. Instale el `.vsix` de Releases con `code --install-extension picbrncraft-x.y.z.vsix` (no con doble clic). Incluye el programa. PyxPic 0.1.35 o posterior la usa para grabar desde su propio panel.
2. Solo para usar otro ejecutable: ajuste `k150.executablePath`.

Permite programar y verificar desde la barra de estado, la paleta de comandos o el clic derecho sobre un `.hex`. Ajustes principales: `k150.chip`, `k150.port`, `k150.usbDirect`, `k150.simulate`.

- **Grabar** (⚡): graba el `.hex` ya compilado del archivo activo, sin compilar.
- **Grabar y compilar** (🛠): compila con la extensión PyxPic IDE y graba el resultado; el botón solo aparece si PyxPic está instalada.
- **Fusibles**: «PicBrnCraft: Configurar los fusibles del chip» (o el botón «Configurar fusibles…» del aviso de grabar) elige cada fusible y lo guarda en el proyecto, en `.vscode/settings.json` (`k150.fuses`, por chip). Al grabar mandan sobre los del HEX.
- Ponga `k150.chip` en el PIC del proyecto antes de grabar: con otro chip la grabación falla después de borrar.

# Drivers y datos

## Driver integrado (`pl2303.rs`)

Modo usuario sobre **WinUSB** con `nusb`. VID `067B`, PID `2303` o `2304`; bulk `0x02` y `0x83`; `SET_LINE_CODING` a 19200 8N1. La secuencia de arranque reproduce las peticiones de `ser2pl64.sys` 3.3.11.152. Probado en un adaptador `067B:2303`. Un driver de kernel exigiría firma de Microsoft.

## Cambio de driver (`drvinstall.rs`)

Lista los `oem*.inf` del adaptador y un WinUSB (si no hay, genera un INF sin catálogo firmado). Instala con `UpdateDriverForPlugAndPlayDevicesW`, relanzando la app con `runas`. **Cambia el sistema:** no ejecutarlo en pruebas automáticas.

## Datos en `%APPDATA%\PicBrnCraft`

| Archivo | Contenido |
|---|---|
| `config.json` | Ajustes |
| `chips.cid` | Lista base propia |
| `user_chips.cid` | Chips añadidos o corregidos |
| `winusb\` | INF generado |

Carga de chips: `--cid` → lista propia → importación única de un `chipdata.cid` → lista incluida. Sobre esa lista se aplica la revisión V2 de `chipdata.cid` (DIYPACK25 Expansion Pack V2, 2008; `chip_updates.rs`) y después los chips propios.

La revisión V2 agrega 12F508, 12F510, 12F635, 16F636 y 16F639 si faltan, y corrige 13 datos: el ID de 18F2420, 18F2520 y 18F4420; el ID de 12C672, 12CE674 y 16C66 (no tienen); el retardo de grabación de 16F627(A) y 16F628(A), y el núcleo de 16F54, 16F57 y 16F59 (`NewF12B`). Cada dato se cambia solo si aún tiene el valor viejo, así que lo editado a mano se respeta. El 16F639 usa la ROM y la EEPROM de su hoja de datos (2048 palabras, 256 bytes), no las de la V2. Los fusibles reordenados de la V2 no se aplican. Nada de esto se ha probado en una placa.

## Formatos

`chipdata.cid`: bloques `Clave=Valor` desde `CHIPname=` hasta una línea vacía, más líneas `LISTn FUSEm`. El ID se compara sin los 5 bits de revisión.

| Intel HEX | ID | Fusibles | EEPROM |
|---|---|---|---|
| 12 y 14 bits (palabras) | `0x2000` | `0x2007` / `0x0FFF` | `0x2100` |
| 18F (bytes) | `0x200000` | `0x300000` | `0xF00000` |

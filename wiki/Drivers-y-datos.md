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

Carga de chips: `--cid` → lista propia → importación única de un `chipdata.cid` → lista incluida. Después se aplican los chips propios.

## Formatos

`chipdata.cid`: bloques `Clave=Valor` desde `CHIPname=` hasta una línea vacía, más líneas `LISTn FUSEm`. El ID se compara sin los 5 bits de revisión.

| Intel HEX | ID | Fusibles | EEPROM |
|---|---|---|---|
| 12 y 14 bits (palabras) | `0x2000` | `0x2007` / `0x0FFF` | `0x2100` |
| 18F (bytes) | `0x200000` | `0x300000` | `0xF00000` |

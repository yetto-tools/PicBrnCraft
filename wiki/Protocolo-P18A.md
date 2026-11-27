# Protocolo P18A

Deducido del firmware `epk150.hex`. Direcciones y puntos estimados en [MECHANICS.md](https://github.com/yetto-tools/PicBrnCraft/blob/main/app/MECHANICS.md).

Enlace: 19200 8N1, reinicio por pulso en DTR (estimado). Al arrancar la placa envía la letra B y su tipo (`0x03` = K150).

Secuencia: reinicio → B + tipo → P → 3 (configurar) → 4 (voltajes) → operación → 5 → 1.

| Nº | Comando | Respuesta |
|---|---|---|
| 1 | Salir | `Q` |
| 2 | Eco | el mismo byte |
| 3 | Configurar chip (11 bytes) | `I` |
| 4 / 5 / 6 | Encender / apagar / reiniciar voltajes | `V` / `v` / `V` |
| 7 / 8 | Programar ROM / EEPROM | `Y` por bloque, `P` al final |
| 9 / 17 | ID y fusibles (12-14 bits / 18F) | `Y` |
| 10 | Calibración | `Y`, `C` o `F` |
| 11 / 12 / 13 | Leer ROM / EEPROM / configuración | datos |
| 14 | Borrar | `Y` |
| 15 / 16 | ROM / EEPROM en blanco | `Y` o `N` |
| 18 / 19 | Esperar chip dentro / fuera | `A`, `Y` |
| 20 / 21 | Versión / protocolo | 1 byte / `P18A` |

Los 11 bytes del comando 3: ROM (2), EEPROM (2), núcleo, banderas, ProgramDelay, secuencia, EraseMode, intentos y PanelSizing.

**Voltajes:** VCC = RB5, VPP1 = RB6, VPP2 = RB7; espera ≈ 8,2 ms (≈ 16 µs en «Fast»). `ProgramDelay` en unidades de ≈ 98,7 µs. Reloj ICSP ≈ 125 kHz.

**Limitaciones:** con `bit14_B` no se escribe `0x2008`; la respuesta de fusibles no garantiza la escritura, hay que leer.

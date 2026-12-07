# Hoja de mecánicas — K150 / microbrn

## De dónde salió cada dato

* **microbrn.exe** está comprimido con nPack (sección CODE con entropía 7,94; el
  punto de entrada `0x4fd1b0` es el desempaquetador). Ghidra solo ve el
  desempaquetador, así que **ninguna regla del protocolo se pudo leer de su código**.
  De él sí se leyeron los formularios Delphi (recursos `TPROJFM`, `TFUSEEDITFM`,
  `TFUSEVALFM`, `TOSCCALFM`, `TERASEFM`, `TPORTFM`): botones, menús y diálogos.
* El **protocolo** se dedujo desensamblando el firmware de la placa,
  `epk150.hex` (PIC16F628A, 2013 palabras), con un desensamblador PIC14 propio.
  Las direcciones de abajo son direcciones de palabra de ese firmware.
* La **lista de chips** es `chipdata.cid` (159 chips), leída tal cual en tiempo de ejecución.
  Encima se aplican las correcciones y los 5 chips nuevos de la revisión V2 (`chip_updates.rs`).
  El firmware de esa revisión (`ep2k150.hex`, 2016 palabras) responde igual: `P18A`, misma UART,
  mismo arranque y 25 comandos; solo cambian tiempos internos y direcciones.

## Formato de chipdata.cid

Bloques `Clave=Valor` desde `CHIPname=` hasta la línea vacía:
`INCLUDE`, `KITSRUS.COM` (encapsulado: 8pin, 14pin, 18pin, 28Npin, 40pin, 0pin = solo ICSP),
`EraseMode` (0-7), `FlashChip`, `PowerSequence`, `ProgramDelay`, `ProgramFlag2`,
`PanelSizing`, `CoreType`, `ROMsize` (hex, palabras), `EEPROMsize` (hex, bytes),
`FUSEblank` (una palabra hex por fusible), `CPwarn`, `CALword`, `BandGap`, `ICSPonly`,
`ChipID` (FFFF = sin ID). Líneas `LISTn FUSEm "Nombre" "Opción"=HEX ...`.

**Fusibles**: la máscara de una lista son los bits en que difieren sus opciones;
elegir una opción = `(palabra & !máscara) | (opción & máscara)`. Leer la opción
actual = la que coincide con la palabra bajo esa máscara.

**ID del chip**: se compara ignorando los 5 bits bajos (revisión): `(leído & FFE0) == (ChipID & FFE0)`.
16F887 → `2080`.

## Protocolo serie P18A (firmware epk150.hex)

| Dato | Valor | Fuente |
|---|---|---|
| Arranque | envía `'B'` y luego `0x03` (K150) | 0x0D5–0x0E4 |
| UART | 8N1, SPBRG=0x12, TXSTA=0x24 (BRGH) | 0x0D8–0x0DF |
| Velocidad | 19200 baudios, cristal de 6 MHz | ayuda microbrn.hlp (offsets 0x825C y 0x7711); 6 MHz/(16·19) ≈ 19737 |
| Reinicio | pulso en DTR, polaridad elegible (menú "Reset Polarity") | menú del original; línea DTR **confirmada en hardware** con polaridad positiva (`dtr_positive=true`): K150 tipo 3 y Prolific PL2303 en COM8, 39 operaciones correctas en 12F675, 16F887 y 16F628A según los logs de diagnóstico (2026-12-06); la polaridad negativa **no se ha probado** |
| `'P'` | responde `'P'` y apaga salidas | 0x024 |
| Tabla de comandos | `addwf PCL` en 0x034, comando > 25 → `'Q'` | 0x02F–0x04D |

| Nº | Comando | Envío | Respuesta | Rutina |
|---|---|---|---|---|
| 0 | nada | — | — | 0x029 |
| 1 | salir | — | `'Q'` | 0x0EF |
| 2 | eco | 1 byte | el mismo byte | 0x0CC |
| 3 | configurar chip | 11 bytes | `'I'` | 0x116 |
| 4 | encender Vcc/Vpp | — | `'V'` | 0x0B4 |
| 5 | apagar | — | `'v'` | 0x62A |
| 6 | reiniciar voltajes | — | `'V'` | 0x605 |
| 7 | programar ROM | cuenta (2 B, alto primero) | `'Y'`, luego `'Y'` por cada bloque de 32 bytes, final `'P'` o `'N'`+dirección(2)+dato(2); **la `N`+dirección+dato también llega en lugar de la `Y` de un bloque** (observado en hardware, 12F675, 16F628A y 16F887, 2026-12-06; la dirección se infiere de los bytes `00 01` que quedaban en la línea, es decir 0001, en el primer bloque; la versión 0.4.2 ya lee y muestra esos 4 bytes) | 0x121 |
| 8 | programar EEPROM | cuenta en bytes (2 B) | `'Y'`, pares de bytes con `'Y'`, **un par extra** al final → `'P'` | 0x188 |
| 9 | ID y fusibles (12/14 bits) | 24 bytes | `'Y'` | 0x1A5 / 0x7A8 |
| 10 | calibración | cal (2) + fusible (2) | `'Y'`, `'C'` falla cal, `'F'` falla fusible | 0x4F4 |
| 11 | leer ROM | — | 2 bytes por palabra, **alto primero** | 0x1A7 |
| 12 | leer EEPROM | — | 1 byte por posición | 0x1BB |
| 13 | leer configuración | — | `'C'` + 26 bytes | 0x09A / 0x3CA |
| 14 | borrar | — | `'Y'` (todas las rutinas terminan en 0x113) | 0x474 / 0x0AC |
| 15 | ROM en blanco | byte alto esperado (0x3F, 0x0F, 0xFF) | `'B'` cada 256 palabras; `'Y'` / `'N'` / `'C'` | 0x438 |
| 16 | EEPROM en blanco | — | `'Y'` / `'N'` | 0x45D |
| 17 | fusibles 18F | 24 bytes | `'Y'` | 0x07B |
| 18/19 | esperar chip dentro/fuera | — | `'A'` y luego `'Y'` | 0x0F3 / 0x103 |
| 20 | versión | — | 1 byte (3) | 0x79A |
| 21 | protocolo | — | `"P18A"` | 0x79C |

**Los 11 bytes del comando 3** (variables 0x20–0x2A): ROM (2, alto primero), EEPROM (2),
núcleo, banderas, ProgramDelay, secuencia de encendido, EraseMode, intentos (ProgramFlag2), PanelSizing.
El documento del protocolo P18A que reproduce picpro (Salamek/picpro, `doc/`, GPL-2.0: solo se consultó, no se copió)
llama a los dos últimos bytes «Program Tries» y «Over Program». El firmware epk150 no los lee (ver más abajo).

* Banderas, según MicroBrn (Microbrn.exe del EP2, 0x478D9B: pone 0 y luego `or [ebx+0x5A4]`): bit0 = CALword
  (`+0x573`), bit1 = BandGap (`+0x57F`), bit2 = núcleo 1 (BIT16_A), bit3 = secuencia "Fast" (`+0x57D`),
  bit4 = chip 16F737, 16F747 o 16F767 (compara el nombre; la cuarta comparación repite «16F767», casi seguro por
  16F777). bit0 se usa en el firmware en 0x441/0x457 (blank check salta la calibración); el bit 4, en 0x307.
  La app pone el bit 4 a los BIT14_C con listas FUSE2: en chipdata.cid son justo 16F737/747/767/777.
* Secuencia de encendido: tabla de 5 entradas en 0x0BA → Vcc=0, VccVpp1=1, VccVpp2=2,
  Vpp1Vcc=3, Vpp2Vcc=4; "VccFastVpp1/2" = 1/2 con bit3.
* EraseMode: tabla de 8 entradas en 0x0AC (0–7).
* **Núcleo** (tablas de 13 entradas en 0x050, 0x05D, 0x07E, 0x09D). Tabla de MicroBrn (Microbrn.exe del EP2,
  0x477A7C, compara CoreType en mayúsculas y guarda en `+0x584`): BIT16_C=0, BIT16_A=1, BIT16_B=2, BIT14_G=3,
  BIT12_A=4, BIT14_A=5, BIT14_B=6, BIT14_C=7, BIT12_B=8, BIT14_E=9, BIT14_F=10, BIT14_H=12; cualquier otro
  (NEWF12B, BIT14_D) = 11. El firmware lo confirma: 8 y 11 van a las mismas rutinas (programar 0x238, leer 0x36B,
  configuración 0x405), las de los Flash de 12 bits (BIT12_B = 16F54/57/59, NEWF12B = 10F2xx/12F50x); y 0–2
  siguen al documento de picpro (0 = 18F6x2x: BIT16_C = 18F6525/6621/8525; 2 = 18Fxx2/xx8: BIT16_B = 18F242,
  18F452...). Hasta la rama fix/core-type-codes la app enviaba BIT16_A=0, BIT16_B=1, BIT16_C=2, BIT12_B=11 y
  NewF12B=12 (este último va a la rutina de programar 0x20F de 14 bits). Derivado: 0–2 usan la lectura de 16 bits
  (0x359); las EEPROM solo existen en 0–3, 6, 9, 10; 3 (16F87/88) y 10 (16F818/819) comparten rutina 0x226.
  MicroBrn trata el 12 con la configuración en 0xFFF (como los de 12 bits), aunque el firmware lo programa y lee
  como 14 bits; ningún chip de chipdata.cid usa BIT14_H.

**Respuesta del comando 13** (buffer 0x55–0x6E): ID del chip (2, little-endian),
ID de usuario (8; en 14 bits solo los 4 primeros, byte bajo de cada palabra),
7 fusibles (little-endian), calibración (2, little-endian). Según el documento de picpro, Fuse2 y Fuse3 pueden ser
CONFIG2 (0x2008) y la calibración de fábrica (0x2009) del 16F88x; la ventana los muestra como solo lectura (`Image::config2`
y `Image::cal2009`, solo después de Leer). Microchip dice que el borrado en bloque no toca 0x2009.

**Cuerpo de 24 bytes de los comandos 9/17**: `"00"`, 8 bytes de ID (4 en 12/14 bits,
relleno 0xFF), 7 palabras de fusibles little-endian (relleno 0xFFFF).

## Voltajes, tiempos y 16F88x (detalle en la ventana Ayuda → Notas)

* Salidas: RB5 = VCC (0x624), RB6 = VPP1 (0x626), RB7 = VPP2 (0x628). Secuencias 0x608–0x618:
  0 Vcc, 1 VCC→VPP1, 2 VCC→VPP2, 3 VPP1→VCC, 4 VPP2→VCC. Espera entre ambas ≈ 8,2 ms
  (0x645) o ≈ 16 µs con el bit 3 (0x620/0x63D).
* ProgramDelay: unidad ≈ 98,7 µs (0x634). Borrado en bloque: 32,8 ms por paso (0x64D).
* Reloj ICSP ≈ 125 kHz (12 ciclos por bit en 0x5E7 y 0x598); cristal de 6 MHz.
* bit14_B: palabra = 0x02, 0x08, ProgramDelay, 0x04 (compara), 0x06; las 3FFF se saltan (0x66C).
  EEPROM = 0x03, 0x08, ProgramDelay, 0x06 (0x244). Fusibles (0x2FD): ID 0x2000–0x2003 y solo 0x2007.
* 0x2008 solo se escribe con bit14_G (0x18/0x17, siempre) o bit14_C + bandera bit 4 (0x08/0x0E, 0x307).
  La app pone el bit 4 como MicroBrn (ver «Banderas»).
* ProgramFlag2 (registro 0x29) y PanelSizing (0x2A) nunca se leen en el firmware; el bit 2 de banderas tampoco.
* EraseMode (0x0AC): 0 → 0x476 quitar CP estilo 16F84; 1/3 → 0x49C (0x00, 0x09); 2 → 0x4A2 (0x09, 0x00, 0x09, 0x0B);
  4 → 0x4AD (18F); 5 → 0x4E3 (0x00, 0x1F); 6/7 → 0x4E8/0x4EE (al final, 0x09).

## Firmwares de la placa y fixhex2

* Huellas (SHA-256 de los bytes decodificados, en firmware.rs) de epk150, epk128, epk149a,
  epk149bf y epk182. La copia de respaldo que compartió la persona es idéntica a epk150.hex.
* Tipo enviado tras la 'B': K128 = 0, K149-A = 1, K149-B..F = 2, K150 = 3, K182 = 5
  (patrón `movlw 'B'; movwf TXREG; movlw X; movwf TXREG` en cada epk*.hex). Todos responden "P18A" y aceptan comandos 0–25.
* Configuración del 16F628A en los cinco: 0x032A = HS, sin WDT, MCLR activo, LVP apagado y
  **protección de código activada** (bit 13 = 0): un chip ya grabado no se puede leer para respaldo.
* fixhex2.exe también está comprimido con nPack (solo se lee su versión: "Newfound Electronics",
  1.00). Según readme_ep.pdf convierte líneas HEX de número impar de bytes, que MicroBrn no acepta.
  La app hace lo mismo (rellena con FF el byte que falta de cada palabra y reescribe líneas pares
  alineadas). Lo que fixhex2 hiciera además con los HEX de 18F no se pudo leer.

## Chip USB-serie y driver

* La carpeta "PIC Programmer Drivers" trae el instalador oficial Prolific PL2303 v1.7.0 (2012-08-01),
  firmado por Prolific Technology Inc. (firma válida, hash coincide). Sus notas dicen que no
  acepta los chips HXA/XA (fin de vida 10/2012) ni los falsificados en Windows 8 o más nuevo (error 10).
* El que funciona en esta PC es PL2303_Prolific_DriverInstaller_v1210.exe (InstallShield 14,
  sin firma en el ejecutable externo). Windows tiene instalado el driver Prolific 3.3.11.152 de
  2010, el que acepta HXA y clones.
* Esta PC registró un PL2303 (VID 067B, PID 2303) como COM3 y adaptadores CH340 (VID 1A86, PID 7523) en el mismo
  puerto USB. La app reconoce PL2303, CH340/CH343, FTDI y CP210x por VID/PID (`cli ports`,
  diálogo Puerto) y prueba la conexión sin encender voltajes (`cli ping`, botón "Probar conexión").

## Driver propio del PL2303 (pl2303.rs)

* Identificadores del chip (captura de la persona): USB\COMPAT_VID_067B&Class_FF&SubClass_00&Prot_00,
  clase propia del fabricante. Conectado en esta PC: 067B:2303, bcdDevice 0300 (HX/HXA/XA o clon), driver Ser2pl.
* Driver en modo usuario con WinUSB (incluido en Windows) y la librería nusb: lecturas/escrituras de
  fabricante (petición 0x01, 0xC0/0x40) con la secuencia de arranque de pl2303_startup del kernel de
  Linux, valor 2 = 0x44 (0x24 en chips H antiguos), vaciado 8/9, SET_LINE_CODING 0x20 (19200, 1 parada,
  sin paridad, 8 bits), SET_CONTROL_LINE_STATE 0x22 (DTR|RTS), bulk 0x02 salida y 0x83 entrada.
* Base de la secuencia: ser2pl64.sys 3.3.11.152 (C:\Windows\System32\drivers, 97 280 bytes,
  driver KMDF, ruta de compilación `src_ser2pl_3311152`), el que funciona con esta placa. Todas las
  peticiones de control pasan por la función 0x1D104; sus 31 llamadas dan:
  - 0x1BE10 escribir registro (0x40, 1, valor = registro, índice = dato); 0x1BECC leer (0xC0, 1, registro | 0x80).
  - 0x29B78 arranque: 0x1BB28 lee la EEPROM (0x1C694: 0x0404 + dirección, estado 0x8484 tras 5 ms
    en 0x1C818, dato 0x8383) buscando 067B; si no está, 0x1BCB0 escribe registros 0,1,2 = 01,00,44
    (01,00,24 en chips tipo < 2); después lee los registros 0, 1, 2.
  - 0x164C8 abrir → 0x1A27C: CLEAR_FEATURE remote wakeup (0x1C3E8), SET_LINE_CODING 0x20 (0x1AB0C),
    0x40/1 valor 0x0B0B índice 2 (tipo ≥ 2); luego 0x1C944: 0x0909 y 0x0808 (vaciar búferes, tipo ≥ 2).
  - 0x1634C SET_CONTROL_LINE_STATE 0x22 (DTR/RTS), 0x1BDA8 SEND_BREAK 0x23, 0x1C024 control de flujo
    (registros 0 y 1), 0x1C9FC GPIO 0x0606, lecturas 0x8686/0x8787/0x8C8C–0x8F8F (estado/GPIO).
  - Velocidad por defecto al arrancar 0x4B0 = 1200 baudios (0x29DAC); la app pone 19200.
* El tipo de chip interno (campo +0x2FC) no se localizó; la app usa "antiguo" si bcdDevice < 0x0300 (**estimado**).
* **Probado en la placa** (noviembre de 2026, adaptador 067B:2303 con WinUSB): conexión, programar,
  leer y borrar funcionan. Un driver de kernel propio no se hizo: Windows de 64 bits exige firma de
  Microsoft.

## Secuencia de cada operación (implementada en ops.rs)

Reinicio (DTR) → `'B'`+firmware → `'P'` → 3 (configurar) → 4 (Vpp) → operación → 5 → 1.

* Programar: [conservar BandGap y OSCCAL leyendo la configuración] → borrar (14) + ciclo (6) si es
  Flash; si no, blank check (15) salvo "Ignorar blank check" → ROM (7, rellenada a
  múltiplos de 16 palabras) → 6 → EEPROM (8; en 12/14 bits con ProgramDelay mínimo 100: 5 → 3 → 4
  antes y después, porque con 50 un 16F628A real escribía datos de EEPROM en la memoria de programa
  y con 100 verificó, diciembre de 2026) → 6 si no se reconfiguró → ID/fusibles (9 o 17) → 6 → verificar
  (leer y comparar, ignorando la palabra de calibración y los bits de fusibles sin opción).
* BandGap (12F629/675, 16F630/676, `BandGap=Y`): bits 13–12 de 0x2007, calibración de fábrica. El firmware solo
  mira la bandera BandGap (bit 1) en la rutina del comando 10 (0x506); el comando 9 graba la palabra tal cual. MicroBrn
  la lee antes de borrar y la restaura con el comando 10 (Serial1RxData, estados 204–205). La app la lee antes de
  borrar y la copia a los fusibles que graba con el comando 9 (`ops.rs`, `BANDGAP_BITS`). **Sin probar en la placa.**
* Leer: 11, 12, 13. Verificar: leer y comparar. Borrar: 14. Blank: 15 y 16.
* Info del chip: 13, 20, 21.

## Archivos HEX

* 12/14 bits: dirección de palabra = dirección de byte / 2, palabra little-endian.
  ID 0x2000–0x2003, fusibles 0x2007 (y 0x2008…), EEPROM 0x2100+. En 12 bits los
  fusibles van en 0x0FFF.
* 18F: ROM en bytes, ID 0x200000, fusibles 0x300000, EEPROM 0xF00000.

## Zócalo

Pin 1 del chip en el zócalo ZIF de 40: 40 y 28 pines → 1, 18 pines → 2, 8 y 14 pines → 13.
Fuente: los dibujos del original (recursos PIN40, PIN28N, PIN18, PIN813, PIN1413). Existe
también una variante con 8/14 pines en el pin 11 (PIN811) para otro modelo de placa; cuál
modelo la usa no se pudo leer del código empaquetado.

## Conector ICSP

* Orden (serigrafía de la placa de la persona usuaria, `attachments/picture-8.jpeg`), desde el
  pad cuadrado: VPP, VDD, GND, PGD, PGC, -NC (con guion, así impreso). Ninguno está rotulado PGM.
* Con el USB a la izquierda y el zócalo arriba, de arriba abajo queda -NC, PGC, PGD, GND, VDD, VPP
  (deducido al cruzar las dos fotos: el pad VPP está a la altura de la fila interior del zócalo).
* Patas de cada PIC (`src/icsp.rs`): escritas a mano según las hojas de datos; no salen de
  `chipdata.cid` ni se probaron en hardware. El 16F59 se deja sin pines a propósito.
* **Sin confirmar:** a qué línea del firmware (VPP1 = RB6 o VPP2 = RB7) está unido el VPP del
  conector. El modo ICSP de la app no cambia ninguna orden: solo el dibujo y los avisos.

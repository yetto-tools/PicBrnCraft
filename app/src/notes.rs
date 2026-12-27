//! Respuestas sobre el 16F887, chipdata.cid y el firmware P18A, deducidas del
//! firmware epk150.hex (direcciones de palabra entre paréntesis). Se muestran en
//! Ayuda › "Notas 16F887 y chipdata.cid".

/// Las notas en el idioma actual.
pub fn text() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::Es => TEXT,
        crate::i18n::Lang::En => TEXT_EN,
    }
}

const TEXT: &str = r#"Reloj de la placa: cristal de 6 MHz › 1 ciclo de instrucción = 0,667 µs.
Todo lo de abajo sale del firmware epk150.hex; lo que no se pudo medir está marcado.

1. ¿Qué falla con el 16F887?
Con CoreType=bit14_B y EraseMode=2 el firmware solo usa comandos ICSP que el 16F88x
sí entiende: 0x00 Load Configuration, 0x02 Load Data (programa), 0x03 Load Data
(EEPROM), 0x04 Read Data, 0x06 Increment Address, 0x08 Begin Programming
(temporizado interno), 0x09 Bulk Erase Program y 0x0B Bulk Erase Data.
Lo que de verdad falta:
 • La segunda palabra de configuración (0x2008) nunca se escribe con bit14_B
   (rutina de fusibles 0x2FD: escribe los 4 ID y solo 0x2007). Tras el borrado
   queda en 3FFF: BOR4V = 4,0 V y sin protección de escritura.
 • La entrada a modo programación con VccVpp1 sube VDD antes que VPP (ver 4).
 • La respuesta 'Y' de fusibles no garantiza nada: 0x2FD termina en 0x113 ('Y')
   sin mirar la verificación. Hay que verificar leyendo.
El "juego de comandos incompatible" del readme es el de las rutinas que sí
escriben 0x2008 (bit14_G): usan 0x18 + 0x17 (End Programming del 16F87/88);
el 16F88x usa 0x0A para terminar.
Leer CONFIG2 sí funciona: el comando 13 lee 0x2007, 0x2008 y 0x2009 (0x3CA).

2. Comandos con EraseMode=2 y CoreType=bit14_B
Borrado (0x4A2): 0x09 › espera 32,8 ms › 0x00 Load Configuration (PC=0x2000)
› 0x09 (borra programa + configuración + ID) › 32,8 ms › 0x0B (EEPROM) › 32,8 ms.
Programa, por palabra (0x208): si es 3FFF solo incrementa; si no: 0x02 + dato,
0x08, espera ProgramDelay, 0x04 lee y compara, 0x06.
EEPROM, por byte (0x244): 0x03 + dato, 0x08, espera ProgramDelay, 0x06 (sin leer).
Fusibles (0x2FD): 0x00 (PC=0x2000), 4 × (0x02 ID, 0x08, espera, 0x04, 0x06),
3 × 0x06, luego 0x02 CONFIG1, 0x08, espera, 0x04.
Lectura de programa: 0x04 + 0x06 por palabra.

3. ¿Se graba 0x2008 con alguna combinación?
Sí, pero no con bit14_B:
 • CoreType=bit14_G (16F87/88): siempre escribe 0x2007 y 0x2008 con 0x18 y 0x17,
   que no son la secuencia del 16F88x.
 • CoreType=bit14_C con el bit 4 de banderas del comando 3 (0x307): escribe 0x2008
   con 0x08 y después envía 0x0E, que no existe en el 16F88x. Con bit14_C también
   cada palabra de programa lleva ese 0x0E extra. Sin probar: no lo use con su
   único chip.
Esta app pone el bit 4 cuando el chip tiene FUSE2 en chipdata.cid (MicroBrn
hacía algo así para 16F737/747/767/777; la regla exacta es estimada).

4. PowerSequence y el orden de VPP/VCC
El firmware admite 5 secuencias (tabla 0x0BA). Las salidas son RB5 = VCC,
RB6 = VPP1, RB7 = VPP2 (rutinas 0x624/0x626/0x628):
 Vcc      : solo VCC
 VccVpp1  : VCC, espera, VPP1
 VccVpp2  : VCC, espera, VPP2
 Vpp1Vcc  : VPP1, espera, VCC   ← VPP primero
 Vpp2Vcc  : VPP2, espera, VCC
La espera es ≈ 8,2 ms; con las variantes "Fast" (bit 3 de banderas) ≈ 16 µs.
PGC (RA1) y PGD (RA0) quedan como salidas en bajo antes de encender.
Entonces sí: en el firmware, Vpp1Vcc activa VPP1 unos 8,2 ms antes que VCC.
Ningún chip de chipdata.cid la usa, así que no está probado en la placa.
VPP1 la usan todos los chips de 28 y 40 pines (MCLR en el pin 1 del zócalo),
así que para el 16F887 en el zócalo la combinación correcta sería Vpp1Vcc.
Límite de la hoja: VIHH (VPP en MCLR) de los 16F88x es 10 a 12 V (DS41287D, tabla
6-1); los 18F2xxx/4xxx piden de VDD + 4,0 V a 12,5 V (DS30009622M, D110). Si el
circuito entrega más, no conecte el chip.
Lo que no se puede saber sin medir: si el circuito de VPP1 entrega los 13 V con
VCC apagado y cuánto tardan en subir. Mídalo sin chip con
Programador › Voltajes y tiempos › Prueba de voltajes (deja los voltajes
encendidos los segundos que elija).

5. VPP1 y VPP2
Son dos salidas distintas del firmware (RB6 y RB7) que llegan a pines distintos
del zócalo. Por el uso en chipdata.cid: VPP1 = pin 1 del zócalo (MCLR de los de
28/40 pines); VPP2 = el MCLR de los chips de 8, 14 y 18 pines en su posición
(18 pines en el pin 2 › pin 5 del zócalo; 8/14 pines en el pin 13 › pin 16).
Esto último es inferido; confírmelo con el circuito o midiendo.

6. ProgramDelay
Unidad ≈ 0,1 ms: cada unidad son 148 ciclos ≈ 98,7 µs (rutina 0x634).
50 › ≈ 4,9 ms después de cada Begin Programming (programa, EEPROM y fusibles).
El 16F88x usa temporizado interno. DS41287D (tabla 6-1): TPROG1 mínimo 3 ms para
programa y configuración y 6 ms para la EEPROM de datos; borrado TERA 5 a 6 ms.
Por eso 50 (≈ 4,9 ms) no cubre la EEPROM: los 16F882…887 pasan a 82 (≈ 8,1 ms,
la espera de la EEPROM en el DFP de Microchip). No hay máximo para TPROG1, así
que esperar de más no daña; cuesta ~3 s por cada 1000 palabras. Se puede cambiar
en Voltajes y tiempos sin tocar el .cid.
18F2xxx/4xxx (DS30009622M, tabla 6): P9 ≥ 1 ms de escritura externa (ProgramDelay 10
la cubre), pero la EEPROM y el borrado con temporizado propio piden P11 = 5 ms
(sondeo P11A = 4 ms). Si el firmware usa este mismo valor para la EEPROM de un 18F,
10 queda corto; no se sabe, así que no se cambió: pruebe con un 18F antes de fiarse.

7. EraseMode, CoreType, ProgramFlag2 y PanelSizing
 • EraseMode (tabla 0x0AC): 0 = quitar protección estilo 16F84 (0x01, 0x07, 0x08);
   1 y 3 = 0x00 + 0x09, 66 ms; 2 = el de arriba; 4 = borrado 18F; 5 = 0x00 + 0x1F;
   6 y 7 = ir al final + 0x09, 66 ms (10F/12F5xx). Siempre responde 'Y'.
 • CoreType: elige las rutinas de programar, leer, EEPROM, fusibles y config
   (13 tipos; ver MECHANICS.md).
 • ProgramFlag2 y PanelSizing: el firmware los recibe pero nunca los lee
   (registros 0x29 y 0x2A sin uso). No hacen nada en P18A del K150.
 • Banderas: bit0 calibración en ROM, bit1 bandgap, bit3 encendido rápido,
   bit4 escribir 2ª palabra (bit14_C). El bit2 no se usa.

8. ¿Guardar omite las zonas en blanco?
En esta app sí, a propósito: guarda la ROM hasta la última palabra con datos y
la EEPROM hasta el último byte distinto de FF; ID y fusibles siempre. Active
Opciones › "Guardar también las zonas en blanco" para guardar todo.
(El readme dice que MicroBrn guarda mal configuración, ID y EEPROM.)

9. ¿Hay código fuente o protocolo?
No se publicó. El readme dice que PROTOCOL.TXT es incorrecto y que los cambios de
P18A no se publican. La única descripción que coincide con el firmware es la de
MECHANICS.md de esta app. Ojo: el readme prohíbe hacer ingeniería inversa del
firmware P18A; este análisis se hizo solo para que la placa funcione con
software nuevo.

Velocidad al programar
 • PC ↔ placa: 19200 baudios, 8N1.
 • Reloj ICSP (PGC): 12 ciclos por bit ≈ 8 µs › ≈ 125 kHz (≈ 5,3 µs alto, 2,7 µs bajo).
 • Por palabra con datos: ≈ 0,4 ms de comandos + ProgramDelay (4,9 ms con 50)
   ≈ 5,3 ms › ≈ 190 palabras/s. Las palabras 3FFF se saltan (≈ 50 µs).
 • 8192 palabras llenas ≈ 44 s; un programa de 1000 palabras ≈ 5 s más el borrado
   (≈ 0,1 s) y la verificación (lectura ≈ 1 s por cada 1000 palabras a 19200).
"#;

const TEXT_EN: &str = r#"Board clock: 6 MHz crystal › 1 instruction cycle = 0.667 µs.
Everything below comes from the epk150.hex firmware; what could not be measured is marked.

1. What fails with the 16F887?
With CoreType=bit14_B and EraseMode=2 the firmware only uses ICSP commands that the
16F88x does understand: 0x00 Load Configuration, 0x02 Load Data (program), 0x03 Load
Data (EEPROM), 0x04 Read Data, 0x06 Increment Address, 0x08 Begin Programming
(internally timed), 0x09 Bulk Erase Program and 0x0B Bulk Erase Data.
What is really missing:
 • The second configuration word (0x2008) is never written with bit14_B
   (fuse routine 0x2FD: writes the 4 IDs and only 0x2007). After erasing it stays
   3FFF: BOR4V = 4.0 V and no write protection.
 • Entering programming mode with VccVpp1 raises VDD before VPP (see 4).
 • The fuses' 'Y' reply guarantees nothing: 0x2FD ends at 0x113 ('Y') without
   looking at the verification. You have to verify by reading.
The "incompatible command set" in the readme is that of the routines that do write
0x2008 (bit14_G): they use 0x18 + 0x17 (End Programming of the 16F87/88);
the 16F88x ends with 0x0A.
Reading CONFIG2 does work: command 13 reads 0x2007, 0x2008 and 0x2009 (0x3CA).

2. Commands with EraseMode=2 and CoreType=bit14_B
Erase (0x4A2): 0x09 › wait 32.8 ms › 0x00 Load Configuration (PC=0x2000)
› 0x09 (erases program + configuration + ID) › 32.8 ms › 0x0B (EEPROM) › 32.8 ms.
Program, per word (0x208): if it is 3FFF only increment; otherwise: 0x02 + data,
0x08, wait ProgramDelay, 0x04 read and compare, 0x06.
EEPROM, per byte (0x244): 0x03 + data, 0x08, wait ProgramDelay, 0x06 (no read).
Fuses (0x2FD): 0x00 (PC=0x2000), 4 × (0x02 ID, 0x08, wait, 0x04, 0x06),
3 × 0x06, then 0x02 CONFIG1, 0x08, wait, 0x04.
Program read: 0x04 + 0x06 per word.

3. Is 0x2008 written with any combination?
Yes, but not with bit14_B:
 • CoreType=bit14_G (16F87/88): always writes 0x2007 and 0x2008 with 0x18 and 0x17,
   which are not the 16F88x sequence.
 • CoreType=bit14_C with flag bit 4 of command 3 (0x307): writes 0x2008 with 0x08
   and then sends 0x0E, which does not exist on the 16F88x. With bit14_C every
   program word also carries that extra 0x0E. Untested: do not use it with your
   only chip.
This app sets bit 4 when the chip has FUSE2 in chipdata.cid (MicroBrn did
something like that for 16F737/747/767/777; the exact rule is estimated).

4. PowerSequence and the VPP/VCC order
The firmware supports 5 sequences (table 0x0BA). The outputs are RB5 = VCC,
RB6 = VPP1, RB7 = VPP2 (routines 0x624/0x626/0x628):
 Vcc      : VCC only
 VccVpp1  : VCC, wait, VPP1
 VccVpp2  : VCC, wait, VPP2
 Vpp1Vcc  : VPP1, wait, VCC   ← VPP first
 Vpp2Vcc  : VPP2, wait, VCC
The wait is ≈ 8.2 ms; with the "Fast" variants (flag bit 3) ≈ 16 µs.
PGC (RA1) and PGD (RA0) are driven low before power is applied.
So yes: in the firmware, Vpp1Vcc turns VPP1 on about 8.2 ms before VCC.
No chip in chipdata.cid uses it, so it has not been tested on the board.
All 28 and 40-pin chips use VPP1 (MCLR at socket pin 1), so for the 16F887 in the
socket the right combination would be Vpp1Vcc.
Datasheet limit: VIHH (VPP on MCLR) of the 16F88x is 10 to 12 V (DS41287D, table
6-1); the 18F2xxx/4xxx need VDD + 4.0 V to 12.5 V (DS30009622M, D110). If the
circuit delivers more, do not connect the chip.
What cannot be known without measuring: whether the VPP1 circuit delivers 13 V with
VCC off and how long it takes to rise. Measure it without a chip with
Programmer › Voltages and timing › Voltage test (it leaves the voltages on for the
number of seconds you choose).

5. VPP1 and VPP2
They are two different firmware outputs (RB6 and RB7) that reach different socket
pins. From their use in chipdata.cid: VPP1 = socket pin 1 (MCLR of 28/40-pin
chips); VPP2 = MCLR of 8, 14 and 18-pin chips in their position
(18 pins: pin 2 › socket pin 5; 8/14 pins: pin 13 › pin 16).
The latter is inferred; confirm it with the schematic or by measuring.

6. ProgramDelay
Unit ≈ 0.1 ms: each unit is 148 cycles ≈ 98.7 µs (routine 0x634).
50 › ≈ 4.9 ms after each Begin Programming (program, EEPROM and fuses).
The 16F88x is internally timed. DS41287D (table 6-1): TPROG1 minimum 3 ms for
program and configuration and 6 ms for data EEPROM; erase TERA 5 to 6 ms.
So 50 (≈ 4.9 ms) does not cover the EEPROM: the 16F882…887 move to 82 (≈ 8.1 ms,
the EEPROM wait in Microchip's DFP). TPROG1 has no maximum, so waiting longer does
no harm; it costs ~3 s per 1000 words. It can be changed in Voltages and timing
without touching the .cid.
18F2xxx/4xxx (DS30009622M, table 6): P9 ≥ 1 ms for externally timed writes (ProgramDelay 10
covers it), but the EEPROM and self-timed erase need P11 = 5 ms (polling P11A = 4 ms).
If the firmware uses this same value for a 18F's EEPROM, 10 is short; it is not known,
so it was not changed: test with a 18F before relying on it.

7. EraseMode, CoreType, ProgramFlag2 and PanelSizing
 • EraseMode (table 0x0AC): 0 = remove protection, 16F84 style (0x01, 0x07, 0x08);
   1 and 3 = 0x00 + 0x09, 66 ms; 2 = the one above; 4 = 18F erase; 5 = 0x00 + 0x1F;
   6 and 7 = go to the end + 0x09, 66 ms (10F/12F5xx). Always answers 'Y'.
 • CoreType: picks the program, read, EEPROM, fuse and config routines
   (13 types; see MECHANICS.md).
 • ProgramFlag2 and PanelSizing: the firmware receives them but never reads them
   (registers 0x29 and 0x2A unused). They do nothing in K150 P18A.
 • Flags: bit0 calibration in ROM, bit1 bandgap, bit3 fast power-up,
   bit4 write 2nd word (bit14_C). Bit2 is not used.

8. Does Save skip blank areas?
In this app yes, on purpose: it saves ROM up to the last word with data and EEPROM
up to the last byte that is not FF; ID and fuses always. Enable
Options › "Also save blank areas" to save everything.
(The readme says MicroBrn saves configuration, ID and EEPROM wrongly.)

9. Is there source code or a protocol document?
None was published. The readme says PROTOCOL.TXT is incorrect and that the P18A
changes are not published. The only description matching the firmware is this app's
MECHANICS.md. Note: the readme forbids reverse engineering the P18A firmware; this
analysis was done only so the board works with new software.

Programming speed
 • PC ↔ board: 19200 baud, 8N1.
 • ICSP clock (PGC): 12 cycles per bit ≈ 8 µs › ≈ 125 kHz (≈ 5.3 µs high, 2.7 µs low).
 • Per word with data: ≈ 0.4 ms of commands + ProgramDelay (4.9 ms with 50)
   ≈ 5.3 ms › ≈ 190 words/s. 3FFF words are skipped (≈ 50 µs).
 • 8192 full words ≈ 44 s; a 1000-word program ≈ 5 s plus erase (≈ 0.1 s) and
   verification (reading ≈ 1 s per 1000 words at 19200).
"#;

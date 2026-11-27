//! Respuestas sobre el 16F887, chipdata.cid y el firmware P18A, deducidas del
//! firmware epk150.hex (direcciones de palabra entre paréntesis). Se muestran en
//! Ayuda › "Notas 16F887 y chipdata.cid".

pub const TEXT: &str = r#"Reloj de la placa: cristal de 6 MHz › 1 ciclo de instrucción = 0,667 µs.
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
El 16F88x usa temporizado interno; revise en la hoja DS41287 el TPINT de
memoria de programa y de configuración/EEPROM (de memoria: ≈ 2,5 ms y ≈ 5 ms).
Si es 5 ms, 50 queda justo; 60 (≈ 5,9 ms) da margen a costa de ~1 s por cada
1000 palabras. Se puede cambiar en Voltajes y tiempos sin tocar el .cid.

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

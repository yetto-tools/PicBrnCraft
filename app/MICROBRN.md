# MicroBrn y Microchip: referencia para PicBrnCraft

Cómo programaba el MicroBrn original, qué dice Microchip que hay que hacer y qué hace PicBrnCraft, paso a
paso. Sirve para decidir cambios en `ops.rs` con dos referencias: la del programa que se reemplaza y la
del fabricante del chip. Cuando MicroBrn y Microchip no coinciden, manda Microchip.

Por ahora cubre los cuatro chips probados en la placa: **PIC16F887, PIC16F876A, PIC16F628A y PIC12F675**.
`MECHANICS.md` sigue siendo la referencia del firmware de la placa (protocolo P18A, tablas, tiempos).

Estado de cada fila: **igual** (PicBrnCraft hace lo mismo que Microchip pide), **distinto** (funciona de
otra forma, sin incumplir), **falta** o **riesgo** (no cumple lo que pide Microchip, o no está comprobado).

## Fuentes

**MicroBrn.** `Microbrn.exe` del *DIYPACK25 Expansion Pack V2* (2008), descompilado con Ghidra 12.2. Delphi
no deja que el análisis normal encuentre las rutinas de la ventana; se crearon a partir de su tabla de
métodos publicados (`DelphiMetodos.java`), y el resultado está en `format C\scripts\microbrn_metodos.c`
(fuera del repositorio). Las rutinas citadas abajo son de ese archivo. `Serial1RxData` es la máquina de
estados: avanza un estado por cada respuesta de la placa, con el estado en el campo `[0x15a]`.

**Microchip.** Especificaciones de programación («Memory Programming Specification»), leídas de las copias
de Microchip. No se guardan en el repositorio; se citan por número, revisión, sección y página.

| Chips | Documento | Copia leída |
|---|---|---|
| 12F629/675, 16F630/676 | DS41191D (2005) | `ww1.microchip.com/downloads/en/DeviceDoc/41191D.pdf` |
| 16F627A/628A/648A | DS41196G (2007) | `ww1.microchip.com/downloads/en/DeviceDoc/41196g.pdf` |
| 16F873A/874A/876A/877A | DS39589C (2010) | `ww1.microchip.com/downloads/en/DeviceDoc/39589C.pdf` |
| 16F882/883/884/886/887 | DS41287D (2009) | `ww1.microchip.com/downloads/en/DeviceDoc/41287D.pdf` |

El texto de los PDF se extrajo con `pypdf`; algunas tablas de tiempos salen con las columnas mezcladas, y
donde un valor no es inequívoco se dice.

## La máquina de estados de MicroBrn

Cada botón comprueba lo suyo, llama a `InitialiseProgrammerVariables(estado)` (envía `P`, el comando 3 y
los 11 bytes) y deja que `Serial1RxData` siga desde el estado 10.

| Botón | Comprobaciones antes de empezar | Estado tras el inicio |
|---|---|---|
| Program (`ProgButtClick`) | nada que grabar; protección de código que no se puede borrar (`CPwarn`); fusibles en el valor de borrado; OSCCAL (`CheckOscalValue`) | 200 y luego 400 (ROM) o 402 (solo EEPROM) |
| Read (`ReadButtClick`) | archivo cambiado sin guardar | 50 |
| Verify (`VerfButtClick`) | nada que verificar | 100 |
| Blank / Erase (`BlankButtClick`) | «This will totally erase the chip» al borrar | 200 (blank) o 250 (borrar) |

Estados comunes:

| Estado | Qué hace | Espera |
|---|---|---|
| 10 | tras el comando 3, envía 20 (versión) | `PI` |
| 11 | comprueba el modelo de placa; si no es el elegido, avisa y cancela | versión |
| 12–14 | 4 (voltajes), 13 (leer configuración, 26 bytes), eco `v` y 5 (apagar) | `V`, `C`+26, `v` |
| 15 | compara el ID del chip; si no coincide pregunta «Continue anyway?» | — |
| 500 | fin («Programming complete.», «Chip has been erased»…) | — |
| 501 | cancelar: envía 1 (salir) | — |

Programar sigue así (las direcciones de cada paso están en `Serial1RxData`):

| Estado | Paso | Comandos |
|---|---|---|
| 200–203 | «Erase Check» | blank check, 6, 5 |
| 204 | «Blank results»: guarda OSCCAL y BandGap del chip | 13 |
| 205… | borrar y restaurar calibración | 14; 10 con OSCCAL y la palabra de fusibles con BandGap (24 en el núcleo 12) |
| 400–401 | ROM | 7 + cuenta, `Y` por bloque, `P`; después 6 (en 18F solo un eco `V`) |
| 402–405 | EEPROM, si hay datos | 8, pares con `Y`, `P`, 6 |
| 406 | ID y fusibles | 9 + 24 bytes (17 en 18F) |
| 430–433 | comprobar fusibles | 5, 4, 13 y compara («Fuse error 0x…») |
| 100–110 | verificar | 11 (ROM), 12 (EEPROM) |

Leído con menos detalle: los estados 11–15 y la condición que decide si se borra (parece borrar solo si
el chip no está en blanco, según la bandera `+0x57E`). La secuencia general es segura; esos detalles no.

## Programar: Microchip, MicroBrn y PicBrnCraft

| Paso | Microchip | MicroBrn | PicBrnCraft | Estado |
|---|---|---|---|---|
| Comprobar el ID del chip | el ID está en 0x2006; los bits bajos son la revisión (DS41191D §3.1, DS41196G tabla 3-2, DS39589C §3.1, DS41287D §4.2) | lo lee y pregunta si no coincide (estado 15) | antes de borrar o programar lo compara (`ops::check_chip_id`) y se detiene si no coincide; la ventana pregunta y la CLI pide `--accept-id` | **corregido** (#24) |
| Entrar en modo programación | 12F675, 16F628A: MCLR a VIHH antes que VDD (DS41191D §2.3, DS41196G §2.3). 16F88X: «VPP primero» **obligatorio** si el chip tiene INTOSC y MCLR interno (DS41287D §3.0, pág. 10) | usa la secuencia de la lista | igual que MicroBrn: 16F887 con VccVpp1 (VDD primero) | **riesgo** en 16F88X (ver abajo) |
| Guardar OSCCAL (12F675) | leer 0x3FF antes de borrar, comprobar que es un RETLW y restaurarla (DS41191D §2.3.1.9 y fig. 2-12, pág. 11) | la lee y la escribe con el comando 10 tras borrar | la lee y la graba como última palabra de la ROM | **distinto**: si la grabación falla a medias el chip queda sin ella |
| Guardar BandGap (12F675) | «The OSCCAL word and BG bits must be read prior to erasing the device and restored» (DS41191D fig. 2-12, nota 1; registro 3-1, nota 2) | la restaura con el comando 10 | la copia a los fusibles que graba. Antes se perdía | **corregido** (#23) |
| Palabra de calibración 0x2009 (16F887) | el borrado no la toca; se recomienda leerla antes y verificarla después (DS41287D §2.3) | no la trata aparte | la muestra después de Leer (`Image::cal2009`), no la compara | **falta** la comprobación |
| Borrar | Bulk Erase y esperar TERA (DS41191D §2.3.1.9, DS41196G, DS39589C §2.5.2, DS41287D §3.2.5) | solo si no está en blanco (sin confirmar) | siempre en los Flash | **distinto** |
| ROM | ver tiempos por chip | 7, `Y` por bloque | 7, rellenada a 16 palabras | igual |
| EEPROM | más lenta que la ROM (ver tiempos) | ProgramDelay de la lista | sube ProgramDelay a 100 si es menor | **igual o mejor** (ver 16F628A) |
| Fusibles | Load Configuration, 0x2007 | 9 + comprobación con 13 | 9 y verificación al final | igual |
| Verificar | — | 11 y 12 | lee todo y compara, ignorando OSCCAL y los bits sin opción | igual |

## Los cuatro chips

ProgramDelay se pasa a tiempo con la unidad del firmware, unos 98,7 µs (`MECHANICS.md`).

| | PIC12F675 | PIC16F628A | PIC16F876A | PIC16F887 |
|---|---|---|---|---|
| Documento | DS41191D | DS41196G | DS39589C | DS41287D |
| ID (Microchip) | `00 1111 110x xxxx` = 0FC0 | `01 0000 011x xxxx` = 1060 | `00 1110 0000 xxxx` = 0E00 | `10 0000 100x xxxx` = 2080 |
| ID en la lista | 0FC0 | 1060 | 0E00 | 2080 |
| Bits de revisión | 5 | 5 | **4** | 5 |
| Entrada | MCLR primero | MCLR primero | MCLR a VIHH (VDD presente) | VPP primero si INTOSC + MCLR interno |
| Secuencia en la lista | Vpp2Vcc | Vpp2Vcc | VccVpp1 | VccVpp1 |
| ROM | TPROG ≈ 2–2,5 ms | TPROG máx. 4 ms | tprog1 mín. 1 ms (8 palabras por escritura) | 3 ms |
| EEPROM | ≈ 5–6 ms | TDPROG máx. **6 ms** | tprog2 10 ms (internamente temporizado; la tabla de comandos dice 4 ms típico) | **6 ms** |
| Borrado | TERA 4–8 ms | TERA máx. 6 ms | tprog3 10 ms | TERA 5–6 ms |
| ProgramDelay en la lista | 80 ≈ 7,9 ms | 50 ≈ 4,9 ms (V2: 70 ≈ 6,9 ms) | 10 ≈ 1,0 ms | 50 ≈ 4,9 ms |
| Qué hay que conservar | OSCCAL (0x3FF) y BandGap (bits 13–12 de 0x2007) | nada | nada | calibración 0x2009 (el borrado no la toca) |

Los tiempos de la fila «ROM», «EEPROM» y «Borrado» salen de las tablas de características AC de cada
documento. En DS41191D y DS39589C las columnas mín./típ./máx. salieron mezcladas al extraer el texto: los
rangos indican los dos números que aparecen.

## Lo que sale de comparar

1. **BandGap del 12F675**: Microchip pide conservarla y PicBrnCraft la perdía al programar. Corregido en
   develop (#23). Borrar (`Op::Erase`) todavía no conserva OSCCAL ni BandGap.
2. **EEPROM del 16F628A**: con ProgramDelay 50 la placa espera ≈ 4,9 ms y Microchip pide hasta 6 ms
   (DS41196G, pág. 20). Explica por qué en diciembre de 2026 sus datos de EEPROM acababan en la memoria de
   programa. El arreglo de la app (100 ≈ 9,9 ms) cumple; la lista V2 (70 ≈ 6,9 ms) también. El 16F887 está
   en el mismo caso (6 ms, lista 50) y el arreglo también lo cubre.
3. **ID del chip antes de programar**: MicroBrn lo comprueba y PicBrnCraft no lo hacía; con un chip equivocado en
   el zócalo se grababa con la secuencia de voltajes y el algoritmo de otro. Corregido en develop (#24): borrar y
   programar comparan el ID antes de tocar el chip.
4. **16F887 con «VDD primero»**: si un programa anterior dejó el chip con oscilador interno y MCLR desactivado,
   Microchip dice que hay que entrar con «VPP primero». La lista usa VccVpp1; la app ofrece Vpp1Vcc pero no
   está probado en la placa.
5. **OSCCAL**: escribirla con el comando 10 justo después de borrar, como MicroBrn, evitaría perderla si la
   grabación falla a medias.
6. **16F876A al límite**: ProgramDelay 10 ≈ 0,99 ms frente a tprog1 mín. 1 ms, y la EEPROM con 100 ≈ 9,9 ms
   frente a tprog2 10 ms. Funcionó en la placa, pero sin margen; conviene confirmar los valores en el PDF.
7. **Calibración 0x2009 del 16F887**: Microchip recomienda leerla antes y verificarla después de programar,
   y no usar el chip si cambió. La app la muestra pero no la compara.
8. **Máscara de revisión**: el 16F876A tiene 4 bits de revisión, no 5. La app compara sin los 5 bits bajos
   (`FFE0`), lo que para el 16F87XA basta (los ID del 873A, 874A, 876A y 877A se distinguen en el bit 5 o
   más arriba), pero no es la máscara del documento.

# Prueba de los 18F2550 y 18F4550: MicroBrn, PICkit 3 y PicBrnCraft

Objetivo: comprobar con chips reales qué leen, borran y graban el PICkit 3 (referencia independiente) y
PicBrnCraft con el K150, empezando por un chip que **ya grabó MicroBrn** (programa de LEDs y música de
Navidad). Este documento es el guion; las tablas están vacías a propósito: **nada de esto está probado**.
La herramienta de comparación es `cli hex-diff` (ver `../COMPARACION-PICKIT3.md`).

## Qué hay para probar

| Ejecutable | Rama | Qué manda para `bit16_B` (18F2550/4550) |
|---|---|---|
| `PicBrnCraft-develop-786ee70.exe` | `develop` | núcleo 1 |
| `PicBrnCraft-core-type-codes-296a5c5.exe` | `fix/core-type-codes` | núcleo 2 (tabla de MicroBrn) |

Están en `app\target\pruebas-18f\` (carpeta ignorada por git; son de release). SHA-256:

```
569fb725f241fa9dfb24ec3823355d5092d9dd7e4b8cf54fef616131f465f3bb  PicBrnCraft-develop-786ee70.exe
1affc9c174a6255fbbad0ebf0e4d4fd55844866e2b19f8a454cd364e4b410465  PicBrnCraft-core-type-codes-296a5c5.exe
```

Compruebe el hash en el otro PC (`Get-FileHash .\archivo.exe`) antes de usarlos. La pregunta que contesta la fase A:
**¿cuál de los dos números de núcleo lee bien el 18F2550?** Se decide con lecturas, sin escribir nada.

Los 18F están en `chipdata.cid` con `INCLUDE=N` (ocultos): en la ventana salen en gris y se buscan por nombre; en la CLI
se eligen con `--chip 18F2550`. Si el programa no encuentra la lista, añada `--cid "<ruta>\chipdata.cid"`.
Con cualquiera de los dos ejecutables ya aplican las correcciones de datos de #41 (blanco y listas de fusibles
del 18F2550/4550 según DS39632E).

## Reglas de seguridad

1. **Mida VPP con el K150 y sin chip** antes de usar PicBrnCraft para escribir (fase 0). El máximo de los 18F es 12,5 V
   (DS30009622M, D110); con VDD = 5 V el mínimo es 9 V. Si pasa, no ponga el chip.
2. **Nunca los dos programadores conectados a la vez** al mismo chip o circuito.
3. **Lea antes de borrar** y guarde ese HEX y el HEX original en dos sitios. Si el chip tiene protección de código, la
   lectura saldrá vacía y no se podrá repetir después de borrar.
4. Un chip por prueba, y una fila de resultados por operación. Si algo sale raro, **pare**: no repita a ver si se arregla.
5. Si PicBrnCraft deja un chip sin responder, **no insista con el K150**: recupérelo con el PICkit 3 (borrado completo).
6. Las pruebas con `--sim` no valen para esto.

## Datos de referencia

| | 18F2550 | 18F4550 |
|---|---|---|
| Device ID (sin los 5 bits de revisión) | 1240 | 1200 |
| Patas / zócalo | 28 (`28Npin`) | 40 (`40pin`) |
| ROM / EEPROM | 16384 palabras (32 KB) / 256 bytes | igual |

Configuración **sin programar** según la tabla 25-1 de DS39632E, por palabra (`CONFIGnH:CONFIGnL`, como la muestra
`cli info`): `0500 1F1F 8300 0085 C00F E00F 400F`. Un chip que MicroBrn dejó con otros valores en CONFIG4L (bits XINST = 0x40
e ICPRT = 0x20) es el efecto del «blanco» de MicroBrn, que pone en 1 todos los bits implementados.

## Fase 0: medir (sin chip)

| | K150 (Voltajes y tiempos › Prueba de voltajes) |
|---|---|
| VDD | |
| VPP en MCLR | |
| Orden en que suben VPP y VDD (osciloscopio, si hay) | |

Criterio: VPP entre 9 y 12,5 V.

## Fase A: referencia, solo lecturas

Con el chip tal como lo dejó MicroBrn. Un solo programador conectado en cada paso. Apunte siempre qué hizo cada paso.

1. **Funcional:** encienda el circuito y compruebe que los LEDs y la música funcionan. Anote cómo.
2. **PICkit 3:** lea todo (programa, EEPROM, ID y configuración) y exporte `a_pickit3.hex`. Anote ID y configuración.
3. **MicroBrn (opcional):** léalo con MicroBrn y guarde `a_microbrn.hex`.
4. **K150 con cada ejecutable**, una vez con cada uno:

```powershell
.\PicBrnCraft-develop-786ee70.exe cli info --chip 18F2550
.\PicBrnCraft-core-type-codes-296a5c5.exe cli info --chip 18F2550
```

   `info` solo lee el ID y la configuración. **Si el ID no sale `1240`+revisión, o sale `FFFF`/`0000`, ese ejecutable no lee bien el
   chip: pase al otro.** Continúe solo con el que lea el ID correcto.
5. Con el ejecutable que leyó bien:

```powershell
.\<ejecutable>.exe cli read --chip 18F2550 a_k150.hex --save-full
.\<ejecutable>.exe cli hex-diff a_pickit3.hex a_k150.hex --chip 18F2550
.\<ejecutable>.exe cli hex-diff a_microbrn.hex a_k150.hex --chip 18F2550     # si hay lectura de MicroBrn
.\<ejecutable>.exe cli hex-diff programa_original.hex a_pickit3.hex --chip 18F2550
```

| Paso | Resultado | Diferencias |
|---|---|---|
| ID leído con PICkit 3 | | |
| `info`: `develop` | | |
| `info`: `core-type-codes` | | |
| `hex-diff` PICkit 3 contra K150 | | |
| `hex-diff` MicroBrn contra K150 | | |
| `hex-diff` HEX original contra PICkit 3 | | |

Configuración leída (por palabra, `CONFIGnH:CONFIGnL`):

| Palabra | Sin programar (hoja) | HEX original | MicroBrn | PICkit 3 | K150 |
|---|---|---|---|---|---|
| FUSE1 (CONFIG1) | 0500 | | | | |
| FUSE2 (CONFIG2) | 1F1F | | | | |
| FUSE3 (CONFIG3) | 8300 | | | | |
| FUSE4 (CONFIG4) | 0085 | | | | |
| FUSE5 (CONFIG5) | C00F | | | | |
| FUSE6 (CONFIG6) | E00F | | | | |
| FUSE7 (CONFIG7) | 400F | | | | |

Qué mirar: en CONFIG4L, **XINST** (0x40) e **ICPRT** (0x20); en CONFIG1H, el modo de oscilador (FOSC); y si el HEX original traía
la configuración o la puso MicroBrn.

**Criterio para pasar a la fase B:** `hex-diff` PICkit 3 contra K150 sin diferencias en ROM, EEPROM, ID ni fusibles. Si hay, pare y
revise antes de escribir.

## Fase B: escribe el PICkit 3, comprueba el K150

1. **PICkit 3:** borrar y comprobar blanco (Blank Check en IPE).
2. **K150:** `cli blank --chip 18F2550` (comprueba que está en blanco, sin escribir). Anote el resultado.
3. **PICkit 3:** grabar `programa_original.hex` y verificar.
4. **K150:** `cli read --chip 18F2550 b_k150.hex --save-full` y `cli verify --chip 18F2550 programa_original.hex`.
5. `cli hex-diff programa_original.hex b_k150.hex --chip 18F2550` y `hex-diff a_pickit3.hex b_k150.hex`.
6. Funcional: ¿suenan los LEDs y la música igual que la grabada con MicroBrn?

| Paso | Resultado | Diferencias |
|---|---|---|
| Blank check PICkit 3 | | |
| `blank` K150 | | |
| Verificar PICkit 3 | | |
| `verify` K150 | | |
| `hex-diff` HEX original contra K150 | | |
| Funcional | | |

## Fase C: escribe PicBrnCraft, comprueba el PICkit 3

Solo si las fases A y B salieron bien. Con el ejecutable elegido en la fase A.

1. **K150:** `cli erase --chip 18F2550` (sin `--accept-id`: si dice que el ID del chip no coincide, **pare**).
2. **PICkit 3:** Blank Check y lectura (`c_blank_pickit3.hex`). Anote si quedó con la configuración sin programar de la hoja.
3. **K150:** `cli program --chip 18F2550 programa_original.hex` (borra, graba y verifica).
4. **PICkit 3:** leer y exportar `c_pickit3.hex`.
5. `hex-diff programa_original.hex c_pickit3.hex --chip 18F2550` y `hex-diff b_k150.hex c_pickit3.hex`.
6. Funcional.

| Paso | Resultado | Diferencias |
|---|---|---|
| `erase` K150 | | |
| Blank check PICkit 3 | | |
| Configuración tras borrar (PICkit 3) | | |
| `program` K150 (mensaje final) | | |
| `hex-diff` HEX original contra PICkit 3 | | |
| Funcional | | |

## Fase D: lo que quedó fuera

- La EEPROM del programa de LEDs y música probablemente no se usa: no prueba el `ProgramDelay`. Para eso, después, el programa
  `prueba_k150.hex` (escribe y comprueba un patrón de EEPROM): grábelo con `--delay 10` y con `--delay 51` y lea con el PICkit 3.
- 18F4550 (40 patas): repetir A, B y C. Revise antes el dibujo del zócalo de PicBrnCraft para el `40pin`.

## Cómo interpretar

- **Diferencia esperada:** bits de configuración que el HEX no define o que el chip no tiene, la calibración del oscilador, y el
  efecto del «blanco» de MicroBrn en CONFIG4L.
- **Fallo:** diferencia en ROM, EEPROM o ID; un chip que graba un programador y no funciona con el otro; un `erase` que deja el chip sin
  responder; o un ejecutable que lee un ID distinto al del PICkit 3.
- Con cualquier fallo, anote el mensaje exacto (`Aviso`, `Fusible n: esperado…, leído…`) y qué ejecutable era.

## Registro de cada operación

```
Fase y paso:           Fecha y hora:
Chip (18F2550/18F4550, marca):
Ejecutable (nombre y SHA) o herramienta (IPE / MicroBrn):
Operación:
Opciones (--delay, --power, --accept-id...):
VPP y VDD medidos:
Resultado y mensaje exacto:
Archivos generados:
hex-diff (resultado completo):
Conclusión:
```

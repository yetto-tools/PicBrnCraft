# Comparación K150 + PicBrnCraft frente a PICkit 3 + MPLAB IPE

Objetivo: tener un resultado **independiente** de lo que graba y lee este programa. El PICkit 3 con las
herramientas de Microchip hace de referencia; `PicBrnCraft cli hex-diff` compara los volcados.
Nada de esto está probado todavía: las tablas de resultados están vacías a propósito.

## Reglas de seguridad

1. **Mida VPP antes de poner un chip** (prueba 0). Si pasa del máximo del chip, no lo conecte.
2. **Nunca los dos programadores a la vez** sobre el mismo chip o el mismo circuito.
3. Antes de borrar o grabar un chip con calibración de fábrica (12F675, 16F88x), **respáldela con el PICkit 3**.
4. Un chip por prueba y un registro por prueba. Si algo sale raro, pare: no repita a ver si se arregla.
5. Las órdenes con `--sim` no prueban nada de esto: tienen que ser contra la placa.

| Chip | VPP en MCLR (fuente) | Notas |
|---|---|---|
| 16F882…887 | 10 a 12 V (DS41287D, tabla 6-1) | VPP primero es obligatorio con INTOSC y MCLR interno (DS41287D §3.0) |
| 18F2xxx/4xxx | VDD + 4,0 a 12,5 V (DS30009622M, D110) | |
| 12F675, 16F628A | VIHH en DS41191D / DS41196G §2.3 | anotar el valor leído de la hoja |
| 16F876A | anotar de su especificación de programación | |

## Material y versiones (llenar una vez)

| Dato | Valor |
|---|---|
| Fecha | |
| PicBrnCraft (versión y commit que muestra «Acerca de») | |
| Placa K150 y versión de firmware (la muestra `cli ping`) | |
| Conexión (COM o USB directo) y driver | |
| PICkit 3 y firmware | |
| MPLAB IPE (versión) | |
| Multímetro / osciloscopio | |

## Cómo sacar los volcados

- **K150:** `PicBrnCraft cli read --chip 16F887 k150.hex` (añada `--save-full` si quiere guardar también las zonas en blanco).
- **PICkit 3:** en MPLAB IPE, elija el chip, **Read**, y guarde el HEX leído (el menú puede llamarse *File › Export Hex*; el nombre exacto varía con la versión). Marque que incluya EEPROM, ID y configuración.
- **Comparar:** `PicBrnCraft cli hex-diff k150.hex pickit3.hex --chip 16F887` (código de salida 0 si son iguales, 2 si difieren; `--json` para guardarlo). `--ignore-cal` no cuenta la palabra de calibración del 12F675 y similares.
  `hex-diff` pasa los dos archivos por el mismo cargador del chip: no cuentan como diferencia el formato del HEX, las zonas en blanco ni los bits de configuración que el chip no define.

## Pruebas

### 0. Voltajes sin chip

| | K150 (Voltajes y tiempos › Prueba de voltajes) | PICkit 3 (IPE, sin chip) |
|---|---|---|
| VDD | | |
| VPP en MCLR | | |
| Orden en que suben VPP y VDD (osciloscopio) | | |
| Tiempo de subida de VPP | | |

Criterio: VPP dentro del rango del chip de la tabla de arriba. Si el K150 pasa del máximo, **parar** y anotar.

### 1. ID y configuración

`cli info --chip X` frente a lo que lee el PICkit 3 (ID de dispositivo, revisión, configuración, calibración).

| Chip | ID K150 | ID PICkit 3 | CONFIG K150 | CONFIG PICkit 3 | ¿Igual? |
|---|---|---|---|---|---|
| | | | | | |

### 2. Grabar con el K150 y leer con el PICkit 3

1. Grabe el HEX de `pruebas-placa/<chip>/prueba_k150.hex` con el K150 (`program --chip X`).
2. Lea con el PICkit 3 (sin tocar el chip) y exporte `pickit3.hex`.
3. `hex-diff prueba_k150.hex pickit3.hex --chip X`.

Criterio: sin diferencias en ROM, EEPROM, ID ni fusibles (la calibración puede diferir si el HEX no la trae).

| Chip | `hex-diff` | Diferencias | Observaciones |
|---|---|---|---|
| | | | |

### 3. Grabar con el PICkit 3 y leer con el K150

Igual que la 2, al revés: grabe con IPE el mismo HEX, lea con `cli read` y compare.

| Chip | `hex-diff` | Diferencias | Observaciones |
|---|---|---|---|
| | | | |

### 4. EEPROM y el `ProgramDelay` nuevo del 16F887

Desde #41 los 16F882…887 usan `ProgramDelay` 82 (≈ 8,1 ms) en lugar de 50 (≈ 4,9 ms): DS41287D pide al menos 6 ms para la EEPROM de datos.

1. Escriba un patrón conocido en la EEPROM (un HEX con 256 bytes distintos, por ejemplo `i ^ 0xA5`).
2. Grabe con el K150 con `--delay 50` y lea con el PICkit 3 (`hex-diff`).
3. Repita con el valor por defecto (82) y, si hace falta, con `--delay 61`.

Criterio: el valor por defecto da cero diferencias. Si con 50 hay bytes mal, queda demostrado que el cambio hacía falta.

| `--delay` | Bytes EEPROM distintos | Tiempo total de grabación | Observaciones |
|---|---|---|---|
| 50 | | | |
| 82 | | | |

### 5. Calibración del 12F675 (OSCCAL) y BandGap

1. Con el PICkit 3, lea y **guarde** la calibración (última palabra de ROM y BandGap de la configuración).
2. Con el K150: `erase --chip 12F675`, después grabe `prueba_k150.hex` con las opciones por defecto.
3. Lea con el PICkit 3 y compare con el respaldo (`hex-diff respaldo.hex despues.hex --chip 12F675`).

Criterio: la calibración queda igual. Si cambió, el borrado no la conserva (pendiente conocido) y hay que restaurarla con el PICkit 3.

| Antes (OSCCAL / BandGap) | Después | ¿Conserva? |
|---|---|---|
| | | |

### 6. VPP primero y MCLR desactivado (16F887)

Solo si las pruebas 0 a 4 salieron bien. Programe con el K150 una configuración con **MCLRE desactivado** y oscilador interno, y compruebe que el K150 sigue pudiendo leer y borrar el chip; si no responde, recupérelo con el PICkit 3 (entra con VPP primero).

| Secuencia (`--power`) | ¿Lee? | ¿Borra? | Observaciones |
|---|---|---|---|
| VccVpp1 | | | |
| Vpp1Vcc | | | |

### 7. Chip sin responder (rescate)

Documentar qué hizo falta para que el PICkit 3 recuperara un chip que el K150 dejó sin responder, si llega a pasar.

## Registro de cada prueba

Copie este bloque por prueba.

```
Prueba nº:            Fecha y hora:
Chip (y lote/marca):
HEX usado y su SHA-256:
Grabó:                (K150 + PicBrnCraft / PICkit 3 + IPE)
Leyó:                 (K150 + PicBrnCraft / PICkit 3 + IPE)
Opciones (--delay, --power, --no-erase, ...):
VPP y VDD medidos:
hex-diff (resultado completo, o --json guardado en archivo):
Diferencias esperadas / inesperadas:
Conclusión y qué cambiaría en el programa:
```

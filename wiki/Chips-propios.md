# Chips propios

Para añadir un PIC que no está en la lista o corregirlo, use los botones bajo el selector o **Opciones › Chips propios**:

| Botón | Qué hace |
|---|---|
| **➕ Nuevo** | Añade un chip, tomando el elegido como base |
| **✏ Editar** | Cambia el chip elegido (también los ocultos). Se guarda como versión propia |
| **✚ Duplicar** | Crea otro chip a partir del elegido |

Es más seguro partir de un chip parecido.

| Campo | Qué escribir |
|---|---|
| Nombre | Sin espacios, por ejemplo `16F1827` |
| Núcleo | Familia de programación |
| ROM, EEPROM | Tamaño en hexadecimal |
| ID del chip | 4 dígitos hex; `FFFF` si no tiene |
| Encapsulado | Posición en el zócalo; `0pin` = solo ICSP |
| Secuencia, EraseMode, ProgramDelay | Según la documentación de programación del chip |
| Fusibles en blanco | Palabras hex separadas por espacios |
| Fusibles | `LISTn FUSEm "Nombre" "Opción"=HEX ...` |

El chip aparece con ★. Si repite el nombre de uno de la lista base, lo reemplaza; con **Quitar cambios / eliminar** vuelve el original.

> Un parámetro equivocado puede dañar el chip.

## Importar desde un paquete DFP de Microchip

Microchip publica un paquete por familia (`Microchip.PIC16Fxxx_DFP.*.atpack`, `PIC18Fxxxx`, `PIC18F-K`, `PIC12-16F1xxx`…: son zips con un `edc/PIC<chip>.PIC` por dispositivo). De ahí salen los datos que sí vienen en la hoja de datos: **ID, ROM, EEPROM, palabras de configuración con sus campos y opciones, y los tiempos de programación**. Lo propio de la placa (núcleo, modo de borrado, secuencia de encendido y zócalo) **no** está en el DFP.

En la ventana: **Archivo › Importar chip desde .atpack…**, elija el paquete y el chip. La lista marca con **K150** los chips que admiten los voltajes de la placa y con **PK3** los que PicBrnCraft maneja con el PICkit 3. El zócalo se propone según las patas del encapsulado por defecto: confírmelo, revise los voltajes y pulse **Guardar en mis chips**. Un chip que la K150 dañaría (no admite 13 V) o no sabe programar se guarda **solo para el PICkit 3**, si es de una familia que PicBrnCraft maneja (PIC16F y PIC18F). Desde la línea de comandos:

```powershell
PicBrnCraft cli import-dfp RUTA --list --only 18F          # qué hay y si la placa puede programarlo
PicBrnCraft cli import-dfp RUTA --chip 16F886 --socket 28Npin
PicBrnCraft cli import-dfp RUTA --chip 18F2550 --like 18F4550 --save-user
```

`RUTA` es un `.atpack`, una carpeta con `.atpack` (o ya descomprimida) o un solo `.PIC`.

- Núcleo, borrado y encendido se toman de `--like CHIP`, o de los chips de la lista que comparten la misma especificación de programación (`psid`) **solo si todos coinciden**. Sin plantilla el chip sale oculto (`INCLUDE=N`) y dice qué falta.
- El encapsulado se da con `--socket`: el DFP solo trae los pines del encapsulado por defecto.
- `ProgramDelay` sale de la espera más larga del DFP (pgm, cfg, eedata); es un estimado y sube el de la plantilla si queda corto.
- Se **bloquean** (salen ocultos y no se guardan): chips con VDD máximo menor que los 5 V de la placa (todos los 18F-J y los `LF` de 3,3 V), sin entrada por alto voltaje en MCLR, y los 16F1xxx («enhanced mid-range»: el firmware P18A no tiene un núcleo para ellos, sus datos son solo de referencia).
- Si el chip ya está en la lista **no se reemplaza**: se muestran las diferencias (ID, ROM, EEPROM, blanco y campos).
- `FUSEblank` sale del valor «Default/Unprogrammed» del DFP, que es el de la tabla de bits de configuración de la hoja de datos (comprobado en los PIC18F2221/2321/4221/4321 con DS39689F). `chipdata.cid` pone en 1 todos los bits implementados en los 18F, lo que deja activos XINST y DEBUG.

Nada de esto se probó contra la placa.


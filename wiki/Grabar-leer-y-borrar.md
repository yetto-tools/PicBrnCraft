# Grabar, leer y borrar

> Coloque el chip como indica el dibujo del zócalo. Un chip al revés se puede dañar.

| Chip | Pin 1 del chip en el pin del zócalo de 40 |
|---|---|
| 40 y 28 pines | 1 |
| 18 pines | 2 |
| 8 y 14 pines | 13 (puede variar según la placa) |

![Zócalo con un 16F628A](img/zocalo-16F628A.png) ![Zócalo con un 16F887](img/zocalo-16F887.png)

## Con el asistente

Botón **Asistente**: elegir chip, elegir `.hex`, colocar el chip y **Grabar ahora**.

![Asistente Grabar un PIC, paso de colocar el chip](img/grabar-3-zocalo.png)

![Resultado: chip programado y verificado](img/grabar-4-resultado.png)

## A mano

Elija el chip, **Cargar** el `.hex`, revise **Fusibles** y pulse **Programar**. Por defecto borra antes y verifica después.

Antes de borrar o programar se comprueba el ID del chip del zócalo. Si no es el del chip elegido (o no se detecta ningún chip),
no se toca nada y la ventana dice qué chip parece ser; puede elegir el correcto o seguir con «Programar de todos modos».
Seguir con otro chip aplica la secuencia de voltajes y el algoritmo del elegido. Los chips sin ID (`ChipID=FFFF`) no se pueden
comprobar.

## Leer y respaldar

**Leer** y después **Guardar**. Respalde antes de borrar un chip cuyo programa no tenga. Con protección de código, lo leído no sirve como respaldo.

## Verificar, borrar y blanco

- **Verificar HEX** compara con el archivo cargado. Sin archivo, avisa.
- **Borrar** permite borrar (solo chips Flash) o comprobar.
- **Verificar PIC** (antes Blank) comprueba si está en blanco.

## Fusibles y calibración

Revise oscilador, WDT, MCLRE, LVP y protección de código; el botón **ℹ** de cada fusible explica qué hace (vea [La ventana](La-ventana.md)). En los **16F88x** el firmware de la placa no escribe la segunda palabra de configuración (`0x2008`: BOR4V y protección de escritura de la Flash). La pestaña **Configuración** la muestra como solo lectura (la del HEX o la leída del chip). Si lo cargado pide un valor distinto de `3FFF`, **Programar** avisa y pide confirmación: con «Programar de todos modos» el chip queda con `3FFF` (BOR a 4,0 V y sin protección de escritura). Si su programa usa `BOR4V = BOR40V` y `WRT = OFF`, no le afecta.

Mantenga activa **Conservar calibración original (OSCCAL)**. Use **CALIB** solo si sabe qué valor escribir.

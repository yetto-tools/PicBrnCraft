# Grabar, leer y borrar

> Coloque el chip como indica el dibujo del zócalo. Un chip al revés se puede dañar.

| Chip | Pin 1 del chip en el pin del zócalo de 40 |
|---|---|
| 40 y 28 pines | 1 |
| 18 pines | 2 |
| 8 y 14 pines | 13 (puede variar según la placa) |

![Zócalo con un 16F628A](img/zocalo-16F628A.png) ![Zócalo con un 16F887](img/zocalo-16F887.png)

## Con el asistente

Botón **Asistente**: elegir programador, familia y chip; elegir `.hex`; colocar el chip y **Grabar ahora**. Al terminar de grabar o borrar sale un aviso.

![Asistente Grabar un PIC, paso de colocar el chip](img/grabar-3-zocalo.png)

![Resultado: chip programado y verificado](img/grabar-4-resultado.png)

## A mano

Elija el chip, **Cargar** el `.hex`, revise **Fusibles** y pulse **Programar**. Por defecto borra antes y verifica después.

Antes de borrar o programar se comprueba el ID del chip del zócalo. Si no es el del chip elegido (o no se detecta ningún chip),
no se toca nada y la ventana dice qué chip parece ser; puede elegir el correcto o seguir con «Programar de todos modos».
Seguir con otro chip aplica la secuencia de voltajes y el algoritmo del elegido. Los chips sin ID (`ChipID=FFFF`) no se pueden
comprobar.

## Con un PICkit 3

Elija **PICkit 3** en la tarjeta del programador. El panel derecho dibuja dónde va el chip en la base ZIF y cómo van los jumpers; por ejemplo, para el 16F887 J1 en A y J2 y J3 en 2-3, y para el 16F1829 J1 en B y J2 y J3 en 2-3.

![16F1829 en la base ZIF del PICkit 3](img/pickit3-zif.png)

- Lee y verifica los PIC16F que se programan como el 16F887 y el 16F1829; borra y programa solo esos dos.
- El **12F675** con el PICkit 3 solo se lee, verifica y comprueba en blanco (J1 en B, J2 y J3 en 2-3). Borrar y grabar todavía no: habría que conservar su calibración de fábrica (OSCCAL y BandGap).
- **Qué chips:** PIC16F y PIC18F (no los 18F J ni Q, ni los de línea base). Los que no vienen en la lista se añaden con **Chip › Importar chip desde .atpack…**. Leer, verificar y comprobar en blanco son libres; **borrar o programar un chip sin probar pide confirmación**. Probados: 16F887, 16F1829, 18F4550 y 18F45K22.
- **Límites:** los chips con calibración de fábrica (12F675 y similares) solo se leen.
- El 18F4550 se probó por **cable ICSP** con un condensador de 100 nF entre cada par VDD–VSS; en la base ZIF sin condensadores no respondió.
- El PICkit 3 necesita el firmware de la familia del chip (PIC18F, Midrange o Enhanced Midrange). **PicBrnCraft lo carga solo**, al elegir el chip (sale el aviso «Configurando el PICkit 3»; el PICkit 3 se reinicia y es normal que Windows suene como si lo desconectara) o cuando hace falta (unos 20 segundos; no lo desconecte). Ese firmware es de Microchip y no viene incluido: importe una vez `PICKIT3.jar` con **Importar firmware del PICkit 3**; después no hace falta MPLAB.
- No graba el ID ni programa en LVP.
- Un programa que escribe la EEPROM al arrancar puede hacer fallar la grabación (con MPLAB pasa igual).

## Leer y respaldar

**Leer** y después **Guardar**. Respalde antes de borrar un chip cuyo programa no tenga. Con protección de código, lo leído no sirve como respaldo.

## Verificar, borrar y blanco

- **Verificar HEX** compara con el archivo cargado. Sin archivo, avisa.
- **Borrar** permite borrar (solo chips Flash) o comprobar.
- **Verificar PIC** (antes Blank) comprueba si está en blanco.

## Fusibles y calibración

Revise oscilador, WDT, MCLRE, LVP y protección de código; el botón **ℹ** de cada fusible explica qué hace (vea [La ventana](La-ventana.md)). En los **16F88x** el firmware de la placa no escribe la segunda palabra de configuración (`0x2008`: BOR4V y protección de escritura de la Flash). La pestaña **Configuración** la muestra como solo lectura (la del HEX o la leída del chip). Si lo cargado pide un valor distinto de `3FFF`, **Programar** avisa y pide confirmación: con «Programar de todos modos» el chip queda con `3FFF` (BOR a 4,0 V y sin protección de escritura). Si su programa usa `BOR4V = BOR40V` y `WRT = OFF`, no le afecta.

Mantenga activa **Conservar calibración original (OSCCAL)**. Use **CALIB** solo si sabe qué valor escribir.

## Fecha de grabación en el ID (18F)

Al programar un 18F, si `IDLOC2`, `IDLOC3` e `IDLOC4` vienen vacíos (`FF`), se anota la fecha del día (año, mes y día; por ejemplo `26 12 28`). `IDLOC0` e `IDLOC1` quedan para la versión de tu programa. Si ya traen algo no se tocan, y **Leer** muestra la fecha en el registro. Se desactiva en las opciones (o con `--no-date`). Con el PICkit 3 los 16F no graban el ID.

# Guía visual

Recorrido con capturas de la versión 0.6.0, con un programa de parpadeo para el 16F887. Son del **programador simulado**, salvo la de la placa conectada.

## Al arrancar

![Pantalla de bienvenida](img/splash.png)

## El K150 y cómo se conecta

![Cadena de conexión: PC, adaptador USB-serie, placa K150 y PIC](img/k150-conexion.svg)

El programa habla con la placa por un puerto serie (real o del adaptador USB) o, con un PL2303, directamente por USB. Vea [Conexión y drivers](Conexión-y-drivers.md).

## Con la placa conectada

Una K150 real en un PL2303, con el 16F887 en el zócalo (captura de una versión anterior). La tarjeta se pone en verde cuando la placa responde; esa comprobación no enciende voltajes ni lee el chip.

![K150 conectado y listo en COM2](img/conectado.png)

## Dónde va cada PIC en el zócalo

El programa dibuja la posición según el chip elegido. El punto amarillo marca el pin 1 y la muesca va hacia la palanca.

| 8 pines (12F675) | 18 pines (16F628A) |
|---|---|
| ![12F675: pin 1 en el pin 13 del zócalo](img/zocalo-12F675.png) | ![16F628A: pin 1 en el pin 2 del zócalo](img/zocalo-16F628A.png) |

| 28 pines (16F876A) | 40 pines (16F887) |
|---|---|
| ![16F876A: pin 1 en el pin 1 del zócalo](img/zocalo-16F876A.png) | ![16F887: pin 1 en el pin 1 del zócalo](img/zocalo-16F887.png) |

> Un chip al revés o desplazado se puede dañar al encender los voltajes.

## Grabar sin sacar el PIC (ICSP)

![Conector ICSP de la placa y patas del PIC](img/icsp.png)

Lea los avisos de [La ventana](La-ventana.md#conexión-icsp): todavía no está confirmado en hardware.

## Con un PICkit 3

El panel derecho dibuja la base ZIF, la posición del PIC y los jumpers J1–J3, o el cable ICSP.

![16F1829 en la base ZIF del PICkit 3](img/pickit3-zif.png)

![Conexión ICSP del 16F1829 con el PICkit 3](img/pickit3-icsp.png)

## Primer uso

![Asistente Configurar el K150](img/asistente-configurar.png)

![Asistente de driver y conexión](img/asistente-driver.png)

## Grabar un PIC con el asistente

**1. Elegir el chip**

![Paso 1: elegir el chip](img/grabar-1-chip.png)

**2. Elegir el archivo `.hex`**

![Paso 2: elegir el archivo](img/grabar-2-archivo.png)

**3. Colocar el chip**

![Paso 3: colocar el chip en el zócalo](img/grabar-3-zocalo.png)

**4. Grabar y ver el resultado**

![Paso 4: chip programado y verificado](img/grabar-4-resultado.png)

Al terminar de grabar o borrar sale un aviso, con sonido:

![Aviso de programación terminada](img/aviso.png)

## La ventana principal

Después de grabar: la memoria del programa, el registro de la operación, la tarjeta de estado y el zócalo.

![Ventana principal tras grabar en el programador simulado](img/grabado.png)

Para cada parte, vea [La ventana](La-ventana.md).

# Conexión y drivers

> Esta página trata de la placa K150. El **PICkit 3** usa el driver HID de Windows y no necesita instalar nada: elíjalo en la tarjeta del programador (ver [Grabar, leer y borrar](Grabar-leer-y-borrar.md)).

## Primer uso

La primera vez se abre el asistente **Configurar el K150** (también en **Ayuda › Asistentes**): conectar la placa, elegir la conexión y probarla. La prueba no enciende voltajes. Sin placa puede usar el **simulador**.

![Asistente de driver y conexión](img/asistente-driver.png)

## Dos formas de conectarse

| Conexión de la app | Driver en Windows | Detalle |
|---|---|---|
| **Windows (puerto COM)** | El del fabricante | La placa aparece como `COMx` |
| **Integrado (USB directo)** | WinUSB | Solo PL2303. La placa deja de ser un puerto COM |

Si el puerto COM le funciona, no necesita cambiar nada. El modo integrado sirve cuando el driver de Prolific rechaza el adaptador (error 10).

## Tarjeta «Driver en uso»

- **Driver de Windows:** elige e **instala** el driver. Pide permisos de administrador.
- **Conexión de la app:** cambia solo cómo se conecta el programa.
- **Administrador de dispositivos...:** abre la guía y la herramienta de Windows.

## Pasar a USB directo

> Después, otros programas (como MicroBrn) ya no ven la placa.

1. En **Driver de Windows**, elija WinUSB y pulse **Instalar**.
2. Acepte el aviso y reconecte la placa si no se actualiza sola.
3. Compruebe que la conexión diga `Integrado (USB directo)` y pulse **Comprobar**.

El archivo de WinUSB que genera la app no lleva firma y Windows puede rechazarlo. Entonces, en el Administrador de dispositivos: clic derecho en el adaptador › **Actualizar controlador** › **Buscar en mi equipo** › **Elegir en una lista** › «Dispositivos de bus serie universal» › «WinUsb Device». También sirve Zadig.

## Volver al puerto COM

Instale de nuevo el driver del fabricante desde la app. O desinstale el dispositivo en el Administrador de dispositivos y reconéctelo.

## Elegir el puerto

**Programador › Puerto...**, o doble clic en el puerto de la barra inferior. Velocidad normal: **19200**.

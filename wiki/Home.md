# PicBrnCraft

Programador de microcontroladores PIC para placas **K150** y compatibles (protocolo serie P18A) y **PICkit 3**, con ventana, línea de comandos y extensión de VS Code.

![PicBrnCraft con un programa cargado para el 16F887, en modo simulador](img/principal.png)

| Sección | Para quién |
|---|---|
| [Manual de usuario](Manual-de-usuario.md) | Quien graba chips |
| [Guía visual](Guía-visual.md) | Ver el programa, el zócalo y los pasos con capturas |
| [Manual técnico](Manual-técnico.md) | Quien mantiene el programa |

## Qué está comprobado

| Función | Estado |
|---|---|
| Conectar, programar, leer y borrar con el driver integrado | Probado en una placa K150 real |
| PICkit 3 con el 16F1829: programar, verificar, leer y borrar | Probado en placa |
| PICkit 3 con el 16F887: leer, borrar y programar | Probado en placa en la 0.5; sin repetir en la 0.6.0 |
| Lógica de las operaciones | Pruebas automáticas contra el simulador |
| Cambio de driver desde la app, asistentes y editor de chips | Sin comprobación registrada en hardware |
| Otras placas y otras familias de chips | Sin comprobación registrada en hardware |

> **Advertencia:** programar, borrar, escribir la calibración y la prueba de voltajes actúan sobre el chip y los voltajes reales.

# PicBrnCraft

Programador de microcontroladores PIC para placas **K150** y compatibles (protocolo serie P18A), con ventana, línea de comandos y extensión de VS Code.

![PicBrnCraft con el K150 conectado y un programa cargado para el 16F887](img/principal.png)

| Sección | Para quién |
|---|---|
| [Manual de usuario](Manual-de-usuario.md) | Quien graba chips |
| [Guía visual](Guía-visual.md) | Ver el programa, el zócalo y los pasos con capturas |
| [Manual técnico](Manual-técnico.md) | Quien mantiene el programa |

## Qué está comprobado

| Función | Estado |
|---|---|
| Conectar, programar, leer y borrar con el driver integrado | Probado en una placa K150 real |
| Lógica de las operaciones | Pruebas automáticas contra el simulador |
| Cambio de driver desde la app, asistentes y editor de chips | Sin comprobación registrada en hardware |
| Otras placas y otras familias de chips | Sin comprobación registrada en hardware |

> **Advertencia:** programar, borrar, escribir la calibración y la prueba de voltajes actúan sobre el chip y los voltajes reales.

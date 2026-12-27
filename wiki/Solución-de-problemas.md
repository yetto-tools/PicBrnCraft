# Solución de problemas

| Síntoma | Qué hacer |
|---|---|
| «K150 no detectado» | Otro puerto USB y cable de datos. Revise **Programador › Puerto** |
| La placa no responde | Alimentación y cable; **Comprobar**; pruebe la otra polaridad |
| Error 10 en el PL2303 | [Driver integrado](Conexión-y-drivers.md) o un driver anterior |
| Pide WinUSB y Windows usa Ser2pl | **Usar puerto COM**, o **Instalar WinUSB** |
| Desaparece el `COMx` | Es lo esperado con WinUSB |
| «Verificar» pide un archivo | Cargue el `.hex`, o use **Leer** |
| Falla un fusible al verificar | Compruebe el `.hex` y el chip elegidos |
| El ID no coincide | Chip equivocado, mal colocado o sin contacto |
| «El chip no está en blanco» | Bórrelo, o active **Ignorar blank check** |
| Compilar da «Acceso denegado» | Cierre PicBrnCraft |
| El PICkit 3 no lee el chip | Revise la posición, los jumpers J1–J3 y que tenga el firmware de la familia del chip |
| El PICkit 3 falla al grabar la EEPROM | El programa del chip la escribe al arrancar; borre el chip y reintente |

## Registro de diagnóstico

PicBrnCraft guarda un archivo por ejecución en `%APPDATA%\PicBrnCraft\logs`. El nombre incluye la fecha y hora UTC y termina en `-gui.jsonl` para la ventana o `-cli.jsonl` para la línea de comandos. Cada línea contiene la hora, el nivel, el evento y su mensaje.

Después de reproducir el fallo, use **Ayuda › Copiar ruta del registro** o busque el archivo de esa ejecución en la carpeta `logs`. Si la ventana falló al abrir, puede buscar el archivo desde el Explorador. Puede borrar los registros antiguos cuando ya no los necesite.

En el informe, incluya los pasos, el resultado esperado, el chip, la placa y el tipo de conexión. Indique si el simulador reproduce el fallo y, si usó la CLI, incluya el comando. Si el problema depende de un HEX o de una lista de chips personalizada, adjunte un ejemplo mínimo que pueda compartir. Revise el registro antes de publicarlo y quite rutas, datos personales y valores de memoria sensibles. [Abrir un informe de fallo](https://github.com/yetto-tools/PicBrnCraft/issues/new/choose)

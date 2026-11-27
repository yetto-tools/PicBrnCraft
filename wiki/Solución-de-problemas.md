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

Para informar un fallo, abra un [issue](https://github.com/yetto-tools/PicBrnCraft/issues/new/choose) con el registro de la ventana, el chip, la placa y la conexión.

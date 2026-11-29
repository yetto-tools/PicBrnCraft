# La ventana

## Indicadores

| Color | Significado |
|---|---|
| Verde | K150 conectado y la placa respondió |
| Azul | Simulador listo |
| Ámbar | Adaptador sin confirmar, o comprobando |
| Rojo | K150 no detectado |

**Comprobar** pregunta la versión a la placa sin encender voltajes. **Último firmware** muestra el último `.hex` cargado y la última grabación.

## Botones y zona central

Asistente, Programar, Leer, Verificar, Borrar, Blank, Cargar, Guardar, CALIB, Fusibles, Recargar, Fusionar e Info chip. Las pestañas **ROM**, **EEPROM** y **Configuración** muestran la memoria.

## Selector de chip

El botón con el nombre del chip abre un panel con búsqueda y grupos por familia (los chips propios primero). Los chips ocultos (`INCLUDE=N`) salen en gris y se pueden filtrar con **Mostrar ocultos**. **Enter** elige el primer resultado; **Escape** o un clic fuera cierran el panel.

## Editar la memoria

El visor empieza en **🔒 Solo lectura (RO)**. El interruptor junto a las pestañas (o **Opciones › Edición del visor (RW)**) lo pasa a **✏ Edición (RW)**.

En edición, haga clic en una celda y escriba. Al completar los dígitos (4 en ROM, 2 en EEPROM) el valor se guarda y pasa a la siguiente.

| Tecla | Acción |
|---|---|
| Enter o Tab | Guardar y pasar a la siguiente |
| Shift+Tab | Anterior |
| ↑ / ↓ | Fila de arriba o de abajo |
| Escape | Cancelar |

**Doble clic** en el visor, o **📝 Editor de código…**, abre las tablas de ROM y EEPROM. Permite ir a una dirección y **escribir en bloque** (valores seguidos, separados por espacio o coma). Trabaja sobre una copia: **Aceptar** aplica los cambios y **Cancelar** los descarta.

Los valores cambiados a mano se ven en naranja. Solo están en la memoria de la aplicación: para llevarlos al chip use **Programar**, o **Guardar** para dejarlos en un archivo. Cargar otro archivo, leer el chip o cambiar de chip reemplaza la memoria.

## Ayuda de los fusibles

En **Configuración** y en **Fusibles**, **ℹ** explica qué hace cada fusible y **⚠** marca las opciones que suelen dar problemas. Al hacer clic en **ℹ** se ven el detalle, la recomendación y todas las opciones, con **Usar esta opción** para elegir una. El cambio se graba al programar.

## Menús

| Menú | Contenido |
|---|---|
| **Archivo** | HEX, firmware del programador, líneas impares, recientes, importar lista de chips |
| **Programador** | Operaciones, calibración, tipo de placa, polaridad, voltajes y tiempos, puerto, simulador |
| **Opciones** | Fusibles, lista de chips, chips propios, comportamiento, modo ICSP |
| **Ayuda** | Asistentes, notas, protocolo, acerca de |

> La **prueba de voltajes** (en Voltajes y tiempos) enciende VCC y VPP. **Saque el chip del zócalo.**

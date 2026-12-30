# La ventana

![Ventana principal con un HEX cargado](img/principal.png)

## Indicadores

| Color | Significado |
|---|---|
| Verde | K150 conectado y la placa respondió |
| Azul | Simulador listo |
| Ámbar | Adaptador sin confirmar, o comprobando |
| Rojo | K150 no detectado |

**Comprobar** pregunta la versión a la placa sin encender voltajes. **Último firmware** muestra el último `.hex` cargado y la última grabación.

## Botones y zona central

Asistente, Programar, Leer, Verificar HEX, Borrar, Verificar PIC, Cargar, Guardar, CALIB, Fusibles, Recargar, Fusionar e Info chip. Las pestañas **ROM**, **EEPROM** y **Configuración** muestran la memoria.

**✕ Limpiar** (junto al nombre del archivo, o **Archivo › Limpiar memoria**) quita el programa cargado; si hay cambios sin guardar, pregunta antes. La salida de abajo tiene **Copiar todo**, **Limpiar** y **Abrir carpeta de registros**, también con clic derecho.

Arriba del dibujo, el panel derecho tiene dos pestañas: **Zócalo ZIF** (**Base ZIF** con el PICkit 3) y **Cable ICSP**.

Debajo del selector de chip, las barras **Programa** y **EEPROM** muestran cuánto ocupa lo cargado o leído (al pasar el ratón, lo libre). En los 18F el programa se cuenta en bytes.

## Configuración

Una tabla por cada palabra de configuración, con **Campo, Opción, Categoría y Ajuste**. Las categorías y los ajustes son los del paquete DFP de Microchip de cada chip; si no está en el equipo se muestran descripciones básicas y un botón para descargarlo.

- Cada **Ajuste** es un desplegable. Solo cambia la memoria de la aplicación: el chip cambia al programar.
- **Usar los del HEX** y **↺ HEX** devuelven los fusibles a lo que trae el archivo; **Valores de fábrica** pone los de un chip borrado.
- Clic derecho: ver la información, copiar el fusible o la palabra y abrir el editor de fusibles.

![Pestaña Configuración del 16F887](img/configuracion.png)

## Selector de chip

El botón con el nombre del chip abre un panel con búsqueda y grupos por familia (los chips propios primero). Los chips ocultos (`INCLUDE=N`) salen en gris y se pueden filtrar con **Mostrar ocultos**. **Enter** elige el primer resultado; **Escape** o un clic fuera cierran el panel.

La estrella de cada chip lo marca como **favorito**: los marcados salen arriba, en el grupo **★ Favoritos**, y se guardan en `%APPDATA%\PicBrnCraft\favoritos.txt`.

![Selector de chip abierto, con el grupo Favoritos](img/selector-chip.png)

## Conexión ICSP

El botón **ICSP** (o **Ver conexión ICSP**, bajo el selector) muestra, si el chip lo admite, cómo grabarlo sin sacarlo de su placa: el conector del K150, el color de cada cable, las patas del PIC y los pasos antes de conectar. **Modo ICSP** cambia el dibujo del zócalo por el del conector; no cambia las órdenes que se envían a la placa.

![Vista de conexión ICSP para el 16F887](img/icsp.png)

> **Sin confirmar en hardware.** Antes de la primera grabación por ICSP, sin PIC ni circuito conectado, use **Voltajes y tiempos** y mida VPP entre el conector y GND. Los 16F88x admiten 10 a 12 V en MCLR (DS41287D): si mide más, no conecte el chip. Compare las patas con la hoja de datos de su PIC.

Con un **PICkit 3** la vista muestra su conector de seis pines; la pata 6 solo va a PGM si la configuración cargada tiene LVP activado.

![Conexión ICSP del 16F1829 con el PICkit 3](img/pickit3-icsp.png)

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

![Editor de código con las tablas de ROM y EEPROM](img/editor-codigo.png)

Los valores cambiados a mano se ven en naranja. Solo están en la memoria de la aplicación: para llevarlos al chip use **Programar**, o **Guardar** para dejarlos en un archivo. Cargar otro archivo, leer el chip o cambiar de chip reemplaza la memoria.

## Ayuda de los fusibles

En **Configuración** y en **Fusibles**, **ℹ** explica qué hace cada fusible y **⚠** marca las opciones que suelen dar problemas. Al hacer clic en **ℹ** se ven el detalle, la recomendación y todas las opciones, con **Usar esta opción** para elegir una. El cambio se graba al programar.

![Ventana Editar fusibles](img/fusibles.png)

![Explicación del fusible del oscilador](img/explicacion-fusible.png)

## Menús

| Menú | Contenido |
|---|---|
| **Archivo** | Cargar, recargar y guardar HEX, recientes, fusionar, corregir líneas impares, limpiar memoria |
| **Chip** | Lista de chips, fusibles, chips propios, importar desde `.atpack` o `.cid` |
| **Programador** | Operaciones, tipo de programador, conexión y driver, ajustes de la K150 o firmware del PICkit 3, ICSP, simulador |
| **Opciones** | Al programar, archivos y visor, comprobar al conectar |
| **Ventana** | Tema (del sistema, claro, oscuro) e idioma |
| **Ayuda** | Asistentes, notas, protocolo, actualizaciones, registros, acerca de |

> La **prueba de voltajes** (en Voltajes y tiempos) enciende VCC y VPP. **Saque el chip del zócalo.**

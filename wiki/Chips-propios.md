# Chips propios

Para añadir un PIC que no está en la lista o corregirlo, use los botones bajo el selector o **Opciones › Chips propios**:

| Botón | Qué hace |
|---|---|
| **➕ Nuevo** | Añade un chip, tomando el elegido como base |
| **✏ Editar** | Cambia el chip elegido (también los ocultos). Se guarda como versión propia |
| **✚ Duplicar** | Crea otro chip a partir del elegido |

Es más seguro partir de un chip parecido.

| Campo | Qué escribir |
|---|---|
| Nombre | Sin espacios, por ejemplo `16F1827` |
| Núcleo | Familia de programación |
| ROM, EEPROM | Tamaño en hexadecimal |
| ID del chip | 4 dígitos hex; `FFFF` si no tiene |
| Encapsulado | Posición en el zócalo; `0pin` = solo ICSP |
| Secuencia, EraseMode, ProgramDelay | Según la documentación de programación del chip |
| Fusibles en blanco | Palabras hex separadas por espacios |
| Fusibles | `LISTn FUSEm "Nombre" "Opción"=HEX ...` |

El chip aparece con ★. Si repite el nombre de uno de la lista base, lo reemplaza; con **Quitar cambios / eliminar** vuelve el original.

> Un parámetro equivocado puede dañar el chip.

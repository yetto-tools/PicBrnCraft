# Chips propios

Para añadir un PIC que no está en la lista o corregirlo: **Nuevo chip** o **Copiar y ajustar**, bajo el selector, o **Opciones › Chips propios**. Es más seguro partir de un chip parecido.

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

El chip aparece con ★. Si repite el nombre de uno de la lista base, lo reemplaza; al eliminarlo vuelve el original.

> Un parámetro equivocado puede dañar el chip.

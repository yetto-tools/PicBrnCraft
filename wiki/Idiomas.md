# Idiomas

PicBrnCraft viene en **español (es-GT)** e **inglés (en-US)**. Se cambia en **Ventana › 🌐 Idioma · Language**; por defecto sigue el idioma de Windows (si no es inglés, español).

Se puede **añadir otro idioma sin recompilar**, con un archivo `.json`.

## Añadir un idioma

1. Genere el archivo de partida con todos los textos del programa (el inglés va como punto de partida):

   ```
   PicBrnCraft cli lang-template fr-FR "Français" > fr.json
   ```

2. Abra `fr.json` y traduzca los **valores**. Las **claves** (el texto en español) no se tocan:

   ```json
   {
     "code": "fr-FR",
     "name": "Français",
     "texts": {
       "Listo": "Prêt",
       "Chip propio: {n}": "Puce personnalisée : {n}"
     }
   }
   ```

3. Copie el archivo a una de estas carpetas y reinicie el programa:

   | Carpeta | Para qué |
   |---|---|
   | `%APPDATA%\PicBrnCraft\idiomas\` | Lo usa solo esa persona; no pide permisos de administrador |
   | `lang\` junto a `PicBrnCraft.exe` | Para todos los que usan esa copia (por ejemplo, con el `.zip`) |

   Si el mismo código está en las dos, manda el de `%APPDATA%`. El idioma nuevo aparece en **Ventana › Idioma · Language**. Para probarlo sin cambiar lo guardado: `PICBRNCRAFT_LANG=fr-FR`.

## Reglas del archivo

- `code` es obligatorio (`fr-FR`, `pt-BR`...). `es` y `en` ya vienen incluidos y no se pueden reemplazar. `name` es el nombre que sale en el menú.
- **Lo que no se traduce sale en inglés.** Un valor vacío o una clave que falta cuenta como «sin traducir».
- Los marcadores entre llaves (`{n}`, `{}`, `{0}`) se dejan **tal cual**; se pueden cambiar de lugar dentro de la frase. Dos llaves seguidas (`{{` `}}`) son una llave de verdad.
- Los textos con formato numérico (como `{:04X}`) no se pueden traducir en un archivo: salen en inglés.
- Si una frase en español cambia en una versión nueva del programa, su traducción deja de coincidir y esa frase sale en inglés. Vuelva a generar la plantilla y compare.
- El archivo debe ser JSON válido en UTF-8. Si no lo es, el programa lo ignora y avisa en la consola.

## Qué no cubre

Quedan en inglés cuando se usa un idioma añadido: la ayuda de la línea de comandos (`cli help`), **Ayuda › Notas**, la guía del driver (`driver-guide`) y los menús y mensajes de la **extensión de VS Code** (que sigue el idioma de VS Code con sus propios archivos). Los nombres de fusibles y opciones que vienen de la lista de chips («Oscilador», «Activado»...) sí se traducen: están en la plantilla.

Para el mantenimiento del código, vea [Arquitectura](Arquitectura.md).

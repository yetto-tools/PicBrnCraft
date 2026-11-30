// La tabla de «Ver fusibles»: convierte la respuesta de `PicBrnCraft cli chip --json` en el HTML de una pestaña.
// Sin dependencia de VS Code para poder probarla con `node --test`.
'use strict';

const { label } = require('./i18n');

const escape = (text) => String(text).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

/** `res` es `{ name, rom, eeprom, core, chip_id, fuse_blank: [], lists: [{ fuse, name, options: [{ name, value }] }] }`. */
function fusesHtml(res, lang = 'es') {
  const t = (es, en) => (lang === 'en' ? en : es);
  const several = res.fuse_blank.length > 1; // la columna «Palabra» solo hace falta con más de una
  const facts = [
    ['ROM', `${res.rom} ${t('palabras', 'words')}`],
    ['EEPROM', `${res.eeprom} bytes`],
    [t('Núcleo', 'Core'), res.core],
    ['ID', res.chip_id],
    [t('En blanco', 'Blank'), res.fuse_blank.join(' ')],
  ];
  // un <tbody> por fusible: el nombre ocupa todas las filas de sus opciones
  const groups = res.lists.map((list) => {
    const blank = res.fuse_blank[list.fuse - 1];
    const rows = list.options.map((option, i) => {
      const isBlank = option.value === blank;
      const head = i
        ? ''
        : `<th scope="rowgroup" rowspan="${list.options.length}">${escape(label(list.name, lang))}</th>` +
          (several ? `<td rowspan="${list.options.length}">${escape(list.fuse)}</td>` : '');
      return `<tr${isBlank ? ' class="blank"' : ''}>${head}<td>${escape(label(option.name, lang))}</td>` +
        `<td class="value">${escape(option.value)}</td><td>${isBlank ? '●' : ''}</td></tr>`;
    });
    return `<tbody>${rows.join('')}</tbody>`;
  });

  return `<!DOCTYPE html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<style>
  body { padding: 16px; font-family: var(--vscode-font-family, sans-serif); color: var(--vscode-foreground); }
  h1 { font-size: 1.4em; margin: 0 0 12px; }
  dl { display: flex; flex-wrap: wrap; gap: 8px 24px; margin: 0 0 16px; }
  dt { font-size: 0.85em; opacity: 0.7; }
  dd { margin: 0; font-weight: 600; }
  table { border-collapse: collapse; min-width: 420px; }
  th, td { border: 1px solid var(--vscode-panel-border, #8884); padding: 4px 12px; text-align: left; vertical-align: top; }
  thead th { background: var(--vscode-editorWidget-background, #8882); }
  tbody { border-top: 2px solid var(--vscode-panel-border, #8888); }
  .value { font-family: var(--vscode-editor-font-family, monospace); font-size: 1em; }
  tr.blank td { font-weight: 600; }
  p { opacity: 0.7; font-size: 0.9em; }
</style>
</head>
<body>
<h1>${t('Fusibles del PIC', 'Fuses of the PIC')}${escape(res.name)}</h1>
<dl>${facts.map(([term, value]) => `<div><dt>${term}</dt><dd>${escape(value)}</dd></div>`).join('')}</dl>
<table>
<thead><tr><th>${t('Fusible', 'Fuse')}</th>${several ? `<th>${t('Palabra', 'Word')}</th>` : ''}<th>${t('Opción', 'Option')}</th><th>${t('Valor', 'Value')}</th><th>${t('En blanco', 'Blank')}</th></tr></thead>
${groups.join('\n')}
</table>
<p>● ${t('Opción que tiene el chip recién borrado. La tabla sale de la lista de chips: no lee el chip.', 'Option a freshly erased chip has. The table comes from the chip list: it does not read the chip.')}</p>
</body>
</html>`;
}

module.exports = { fusesHtml };

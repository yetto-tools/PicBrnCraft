// Idiomas de la extensión: español e inglés. Sin dependencia de VS Code para poder probarlo.
// Los menús y ajustes se traducen aparte: package.nls.es.json (español) y package.nls.json (inglés, la base que VS Code
// usa también cuando está en inglés u otro idioma sin traducción; los mensajes siguen la misma regla).
'use strict';

/** 'es' solo si el código lo es; cualquier otro idioma, 'en' (como los menús). */
function fromCode(code) {
  return /^es\b/i.test(String(code || '').trim().replace('_', '-')) ? 'es' : 'en';
}

let lang = 'es';

/** `PICBRNCRAFT_LANG` manda sobre el idioma de VS Code, igual que en el programa. */
function setLanguage(vscodeLanguage) {
  lang = fromCode(process.env.PICBRNCRAFT_LANG || vscodeLanguage);
}

const language = () => lang;
const t = (es, en) => (lang === 'en' ? en : es);

// Nombres de fusibles y opciones que vienen de los datos del chip (en español); solo cambian al mostrarlos en inglés.
const LABELS = {
  Oscilador: 'Oscillator', Activado: 'Enabled', Activada: 'Enabled', Activo: 'Enabled', Habilitado: 'Enabled',
  Desactivado: 'Disabled', Desactivada: 'Disabled', Inactivo: 'Disabled', Deshabilitado: 'Disabled',
  'Protección código': 'Code protection', 'Protección EEPROM': 'EEPROM protection',
};
const label = (name, code = lang) => (code === 'en' && Object.prototype.hasOwnProperty.call(LABELS, name) ? LABELS[name] : name);

module.exports = { fromCode, setLanguage, language, t, label };

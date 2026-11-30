const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { fromCode } = require('../i18n');
const { fusesHtml } = require('../fuses');

const read = (name) => JSON.parse(fs.readFileSync(path.join(__dirname, '..', name), 'utf8'));

test('español con código español; lo demás, inglés, igual que los menús de VS Code', () => {
  for (const code of ['es', 'es-GT', 'es_ES', ' ES ']) assert.strictEqual(fromCode(code), 'es', code);
  for (const code of ['en', 'en-US', 'fr', '', undefined]) assert.strictEqual(fromCode(code), 'en', String(code));
});

test('cada %clave% de package.json está en los dos idiomas, y no sobra ninguna', () => {
  const used = [...fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8').matchAll(/"%([^%"]+)%"/g)].map((m) => m[1]).sort();
  for (const file of ['package.nls.json', 'package.nls.es.json']) assert.deepStrictEqual(Object.keys(read(file)).sort(), used, file);
});

test('la tabla de fusibles sale en inglés cuando se pide', () => {
  const chip = { name: '16F887', rom: 8192, eeprom: 256, core: 'bit14_B', chip_id: '2080', fuse_blank: ['3FFF'], lists: [] };
  assert.match(fusesHtml(chip), /<html lang="es">[\s\S]*Fusibles del PIC16F887/);
  assert.match(fusesHtml(chip, 'en'), /<html lang="en">[\s\S]*Fuses of the PIC16F887[\s\S]*8192 words/);
});

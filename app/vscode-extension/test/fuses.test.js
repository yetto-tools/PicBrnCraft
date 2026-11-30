const test = require('node:test');
const assert = require('node:assert');
const { fusesHtml } = require('../fuses');

const chip = (fuse_blank, lists) => ({ name: '16F876A', rom: 8192, eeprom: 256, core: 'bit14_E', chip_id: '0E00', fuse_blank, lists });
const wdt = (fuse) => ({ fuse, name: 'WDT', options: [{ name: 'Enabled', value: '3FFF' }, { name: 'Disabled', value: '3FFB' }] });

test('una fila por opción y solo la de en blanco queda marcada', () => {
  const html = fusesHtml(chip(['3FFF'], [wdt(1)]));
  assert.ok(html.includes('<th scope="rowgroup" rowspan="2">WDT</th>'));
  assert.ok(html.includes('<tr class="blank"><th scope="rowgroup" rowspan="2">WDT</th><td>Enabled</td>'));
  assert.ok(html.includes('<tr><td>Disabled</td><td class="value">3FFB</td><td></td></tr>'));
  assert.ok(!html.includes('<th>Palabra</th>'));
});

test('con dos palabras de configuración se muestra la columna Palabra', () => {
  const html = fusesHtml(chip(['3FFF', '3FFF'], [wdt(1), wdt(2)]));
  assert.ok(html.includes('<th>Palabra</th>'));
  assert.ok(html.includes('<td rowspan="2">2</td>'));
});

test('los textos de la lista de chips no se interpretan como HTML', () => {
  const html = fusesHtml(chip(['3FFF'], [{ fuse: 1, name: '<b>&"', options: [{ name: 'x', value: '3FFF' }] }]));
  assert.ok(html.includes('&lt;b&gt;&amp;&quot;'));
});

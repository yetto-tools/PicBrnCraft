'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const os = require('os');
const path = require('path');
const pyxpic = require('../pyxpic');

function temp(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'picbrn-'));
  for (const [name, text] of Object.entries(files)) {
    const file = path.join(dir, name);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
  }
  return dir;
}

const TOML = `[project]
name = "parpadeo"
default_target = "cristal"

[target.interna]
device = "PIC16F887"
output = "build/interna.hex"   # comentario

[target.cristal]
device = "PIC16F628A"
config = { WDTE = "OFF" }
output = "build/cristal.hex"
`;

test('lee el PIC declarado en Python y en BASIC', () => {
  assert.strictEqual(pyxpic.declaredDevice('from pyxpic.device import PIC16F628A\n'), 'PIC16F628A');
  assert.strictEqual(pyxpic.declaredDevice("DEVICE PIC16F887 ' placa\n"), 'PIC16F887');
  assert.strictEqual(pyxpic.declaredDevice('print(1)\n'), undefined);
  assert.strictEqual(pyxpic.chipName('PIC16F887'), '16F887');
});

test('un proyecto ofrece sus salidas compiladas, la del perfil por defecto primero', () => {
  const dir = temp({ 'pyxpic.toml': TOML, 'main.py': '', 'build/interna.hex': '', 'build/cristal.hex': '' });
  const found = pyxpic.candidates(path.join(dir, 'main.py'));
  assert.deepStrictEqual(found.map((c) => [c.target, c.chip]), [['cristal', '16F628A'], ['interna', '16F887']]);
});

test('un archivo suelto usa el .hex del mismo nombre y ningún otro', () => {
  const dir = temp({ 'blink.py': 'from pyxpic.device import PIC16F887\n', 'otro.hex': '' });
  const source = path.join(dir, 'blink.py');
  assert.deepStrictEqual(pyxpic.candidates(source), []);
  fs.writeFileSync(path.join(dir, 'blink.hex'), '');
  assert.deepStrictEqual(pyxpic.candidates(source), [{ hex: path.join(dir, 'blink.hex'), chip: '16F887' }]);
});

test('detecta un .hex anterior al fuente', () => {
  const dir = temp({ 'a.py': '', 'a.hex': '' });
  const [source, hex] = [path.join(dir, 'a.py'), path.join(dir, 'a.hex')];
  fs.utimesSync(hex, new Date(1000), new Date(1000));
  assert.ok(pyxpic.isStale(source, hex));
  fs.utimesSync(source, new Date(500), new Date(500));
  assert.ok(!pyxpic.isStale(source, hex));
});

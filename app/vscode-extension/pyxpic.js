// Integración con PyxPic: a partir de un fuente (.py o .bas) decide qué .hex grabar y en qué chip.
// Sin dependencia de VS Code para poder probarlo con `node --test`.
'use strict';

const fs = require('fs');
const path = require('path');

/** El `pyxpic.toml` más cercano subiendo desde la carpeta de `file`. */
function findProject(file) {
  let dir = path.dirname(path.resolve(file));
  for (;;) {
    const candidate = path.join(dir, 'pyxpic.toml');
    if (fs.existsSync(candidate)) return candidate;
    const parent = path.dirname(dir);
    if (parent === dir) return undefined;
    dir = parent;
  }
}

/** Perfiles `[target.x]` de un `pyxpic.toml`: solo se leen `device`, `output` y `default_target`. */
function parseProject(text) {
  const targets = [];
  let section = '';
  let defaultTarget;
  for (const line of text.split(/\r?\n/)) {
    const header = /^\s*\[\s*([^\]]+?)\s*\]\s*(?:#.*)?$/.exec(line);
    if (header) {
      section = header[1];
      if (section.startsWith('target.')) targets.push({ name: section.slice(7) });
      continue;
    }
    const pair = /^\s*(\w+)\s*=\s*(?:"([^"]*)"|'([^']*)')/.exec(line);
    if (!pair) continue;
    const [, key, double, single] = pair;
    const value = double !== undefined ? double : single;
    if (section === 'project' && key === 'default_target') defaultTarget = value;
    else if (section.startsWith('target.') && (key === 'device' || key === 'output')) targets[targets.length - 1][key] = value;
  }
  // El perfil por defecto va primero.
  targets.sort((a, b) => (b.name === defaultTarget) - (a.name === defaultTarget));
  return targets;
}

/** El PIC que declara el fuente: `from pyxpic.device import PIC16F887` o `DEVICE PIC16F887`. */
function declaredDevice(text) {
  const match = /^\s*from\s+pyxpic\.device\s+import\s+(PIC\d+[A-Z]+\d+A?)\b/m.exec(text)
    || /^\s*DEVICE\s+(PIC\d+[A-Z]+\d+A?)\b/im.exec(text);
  return match ? match[1].toUpperCase() : undefined;
}

/** Nombre del chip como lo usa PicBrnCraft (sin el prefijo PIC). */
function chipName(device) {
  return device ? device.replace(/^PIC/i, '').toUpperCase() : undefined;
}

/**
 * Candidatos a grabar para `file`: `{ target, hex, chip }`.
 * En un proyecto, uno por perfil con `output` ya compilado; suelto, el .hex del mismo nombre.
 */
function candidates(file) {
  const declared = chipName(declaredDevice(fs.readFileSync(file, 'utf8')));
  const project = findProject(file);
  if (project) {
    const dir = path.dirname(project);
    const found = parseProject(fs.readFileSync(project, 'utf8'))
      .filter((t) => t.output)
      .map((t) => ({ target: t.name, hex: path.resolve(dir, t.output), chip: chipName(t.device) || declared }))
      .filter((c) => fs.existsSync(c.hex));
    if (found.length) return found;
  }
  const hex = file.replace(/\.[^.\\/]+$/, '') + '.hex';
  return fs.existsSync(hex) ? [{ hex, chip: declared }] : [];
}

/** Verdadero si el fuente cambió después de generar el .hex. */
function isStale(file, hex) {
  return fs.statSync(file).mtimeMs > fs.statSync(hex).mtimeMs;
}

module.exports = { findProject, parseProject, declaredDevice, chipName, candidates, isStale };

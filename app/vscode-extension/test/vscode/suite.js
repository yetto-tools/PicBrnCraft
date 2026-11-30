'use strict';

// Se ejecuta dentro del Extension Development Host. Estos archivos son parte de la extensión, así que `vscode` es el
// mismo objeto que usa ella y se pueden contestar sus diálogos.

const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vscode = require('vscode');

const folder = process.env.PICBRN_TEST_FILES;
const report = (line) => fs.appendFileSync(process.env.PICBRN_TEST_RESULTS, `${line}\n`);
const seen = { questions: [], info: [], error: [] };
let answer;
let pick;

vscode.window.showWarningMessage = async (message, options) => {
  seen.questions.push(`${message} | ${options?.detail || ''}`);
  return answer;
};
vscode.window.showInformationMessage = async (message) => void seen.info.push(message);
vscode.window.showErrorMessage = async (message) => void seen.error.push(message);
vscode.window.showQuickPick = async (items) => (await items).find(pick);

const settings = () => vscode.workspace.getConfiguration('k150');
const write = (name, text) => {
  const file = path.join(folder, name);
  fs.writeFileSync(file, text);
  return file;
};
const HEX = ':020000000028D6\n:00000001FF\n';
const run = (command, ...args) => vscode.commands.executeCommand(command, ...args);

const tests = [
  ['la extensión se activa y registra sus órdenes', async () => {
    const extension = vscode.extensions.getExtension('local.picbrncraft');
    await extension.activate();
    const commands = await vscode.commands.getCommands(true);
    for (const { command } of extension.packageJSON.contributes.commands) assert.ok(commands.includes(command), command);
    assert.strictEqual(settings().get('simulate'), true, 'las pruebas nunca tocan la placa');
    // los menús siguen el idioma de VS Code (package.nls*.json)
    const expected = vscode.env.language.startsWith('es') ? 'Programar chip con el HEX' : 'Program chip with the HEX';
    assert.strictEqual(extension.packageJSON.contributes.commands[0].title, `PicBrnCraft: ${expected}`);
    report(`      idioma de VS Code: ${vscode.env.language}`);
  }],

  ['Grabar de PyxPic usa el ejecutable incluido, el PIC del programa y pide confirmación', async () => {
    const source = write('blink.py', 'from pyxpic.device import PIC16F628A\n');
    write('blink.hex', HEX);
    answer = undefined;
    await run('k150.programPyxPic', vscode.Uri.file(source));
    assert.match(seen.questions[0], /PIC16F628A[\s\S]*simulado/);
    assert.deepStrictEqual(seen.info, [], 'cancelar no graba');
    answer = 'Grabar';
    await run('k150.programPyxPic', vscode.Uri.file(source));
    assert.match(seen.info.join(), /programado/i, seen.error.join());
  }],

  ['Grabar admite C y ensamblador cuando se le da el .hex, y avisa si el fuente es posterior', async () => {
    for (const name of ['main.c', 'luz.S', 'luz.asm']) {
      const hex = write(`${name}.hex`, HEX);
      fs.utimesSync(hex, new Date(1000), new Date(1000));
      const source = write(name, '; fuente\n');
      seen.questions.length = 0;
      seen.info.length = 0;
      answer = 'Grabar';
      await run('k150.programPyxPic', vscode.Uri.file(source), { hex, chip: '16F887' });
      assert.match(seen.questions[0], /PIC16F887[\s\S]*cambió después/, name);
      assert.match(seen.info.join(), /programado/i, `${name}: ${seen.error.join()}`);
    }
    seen.error.length = 0;
    await run('k150.programPyxPic', vscode.Uri.file(write('solo.c', '')));
    assert.match(seen.error.join(), /\.hex/);
  }],

  ['borrar pide confirmación', async () => {
    answer = undefined;
    await run('k150.erase', undefined, { chip: '16F887' });
    assert.match(seen.questions[0], /Borrar el PIC16F887/);
    assert.deepStrictEqual(seen.info, []);
    answer = 'Borrar';
    await run('k150.erase', undefined, { chip: '16F887' });
    assert.strictEqual(seen.info.length, 1, seen.error.join());
  }],

  ['comprobar blanco con el chip que pide otra extensión', async () => {
    await run('k150.blank', undefined, { chip: '16F876A' });
    assert.match(seen.info.join(), /blanco/i, seen.error.join());
  }],

  ['una lista de chips que no existe se informa como error', async () => {
    await settings().update('cidPath', path.join(folder, 'no-existe.cid'), vscode.ConfigurationTarget.Global);
    try {
      await run('k150.blank', undefined, { chip: '16F887' });
      assert.match(seen.error.join(), /No se pudo leer/);
      assert.deepStrictEqual(seen.info, []);
    } finally {
      await settings().update('cidPath', undefined, vscode.ConfigurationTarget.Global);
    }
  }],

  ['«Ver fusibles» abre una sola pestaña con la tabla del chip pedido', async () => {
    const panels = [];
    const create = vscode.window.createWebviewPanel;
    vscode.window.createWebviewPanel = (...args) => {
      const panel = create.apply(vscode.window, args);
      panels.push(panel);
      return panel;
    };
    try {
      await run('k150.showFuses', undefined, { chip: '16F628A' });
      assert.strictEqual(panels.length, 1, seen.error.join());
      assert.match(panels[0].title, /16F628A/);
      assert.match(panels[0].webview.html, /<table[\s\S]*Oscillator/);
      await run('k150.showFuses', undefined, { chip: '16F887' });
      assert.strictEqual(panels.length, 1, 'se reutiliza la pestaña');
      assert.match(panels[0].title, /16F887/);
    } finally {
      vscode.window.createWebviewPanel = create;
      panels.forEach((panel) => panel.dispose());
    }
  }],

  ['un ejecutable que no existe se explica', async () => {
    await settings().update('executablePath', path.join(folder, 'no-existe.exe'), vscode.ConfigurationTarget.Global);
    try {
      await run('k150.blank');
      assert.match(seen.error.join(), /No se pudo ejecutar/);
    } finally {
      await settings().update('executablePath', undefined, vscode.ConfigurationTarget.Global);
    }
  }],

  ['sin carpeta abierta, elegir el simulador se guarda en los ajustes de usuario', async () => {
    assert.strictEqual(vscode.workspace.workspaceFolders, undefined);
    pick = (item) => item.label === 'SIMULADOR';
    await run('k150.selectPort');
    assert.strictEqual(settings().inspect('simulate').globalValue, true);
    assert.deepStrictEqual(seen.error, []);
  }],
];

exports.run = async function () {
  let failed = 0;
  for (const [name, test] of tests) {
    for (const list of Object.values(seen)) list.length = 0;
    try {
      await test();
      report(`ok    ${name}`);
    } catch (error) {
      failed += 1;
      report(`FALLA ${name}\n      ${String(error.message).split('\n').slice(0, 3).join('\n      ')}`);
    }
  }
  report(`${tests.length - failed} de ${tests.length} pruebas dentro de VS Code ${vscode.version}`);
  if (failed) throw new Error(`${failed} pruebas fallaron`);
};

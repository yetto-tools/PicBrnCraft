// Extensión de VS Code para el programador PIC K150.
// Extensión de PicBrnCraft. Llama a `PicBrnCraft cli <orden> --json` y muestra el avance y el resultado.
const vscode = require('vscode');
const cp = require('child_process');
const path = require('path');
const fs = require('fs');
const pyxpic = require('./pyxpic');
const { t, setLanguage, language } = require('./i18n');
const { fusesHtml } = require('./fuses');
const { label } = require('./i18n');

let fusesPanel;
let output;
let status;
let flashItem;
let buildItem;
let bundled; // PicBrnCraft.exe incluido en la extensión

function cfg() {
  return vscode.workspace.getConfiguration('k150');
}

function exePath() {
  const p = cfg().get('executablePath');
  if (p && p.trim()) return p.trim();
  return bundled && fs.existsSync(bundled) ? bundled : 'PicBrnCraft';
}

/** Fusibles guardados en el proyecto para ese chip (`k150.fuses`: { "12F675": "31C4" }); sin ellos mandan los del HEX. */
function savedFuses(chip) {
  const map = cfg().get('fuses') || {};
  const value = map[String(chip || '').toUpperCase()];
  return typeof value === 'string' && value.trim() ? value.trim().toUpperCase() : undefined;
}

function commonArgs(chip) {
  const c = cfg();
  const name = chip || c.get('chip') || '16F887';
  const args = ['--json', '--chip', name, '--baud', String(c.get('baud') || 19200)];
  const fuses = savedFuses(name);
  if (fuses) args.push('--fuses', fuses.replace(/\s+/g, ','));
  if (c.get('port')) args.push('--port', c.get('port'));
  if (c.get('cidPath')) args.push('--cid', c.get('cidPath'));
  if (c.get('simulate')) args.push('--sim');
  if (c.get('usbDirect')) args.push('--usb');
  if (c.get('pickit3')) args.push('--pk3');
  if (c.get('pickit3') && c.get('pickit3Power')) {
    args.push('--pk3-power');
    if (c.get('pickit3Volts')) args.push('--pk3-volts', String(c.get('pickit3Volts')));
  }
  if (c.get('powerSequence')) args.push('--power', c.get('powerSequence'));
  if (c.get('programDelay')) args.push('--delay', String(c.get('programDelay')));
  return args;
}

/** La CLI habla en el mismo idioma que VS Code. */
function cliOptions(extra) {
  return { windowsHide: true, env: { ...process.env, PICBRNCRAFT_LANG: language() }, ...extra };
}

/** Guarda en el área de trabajo; sin carpeta abierta, en los ajustes de usuario. */
function saveSetting(key, value) {
  const target = vscode.workspace.workspaceFolders ? vscode.ConfigurationTarget.Workspace : vscode.ConfigurationTarget.Global;
  return cfg().update(key, value, target);
}

/** El chip que pide otra extensión (PyxPic); sin él, el de los ajustes. Los menús pasan otras cosas como segundo argumento. */
function chipFrom(options) {
  return typeof options?.chip === 'string' && options.chip ? options.chip : undefined;
}

function updateStatus() {
  const c = cfg();
  status.text = `$(circuit-board) ${c.get('chip')} @ ${c.get('simulate') ? 'SIM' : (c.get('port') || t('puerto app', 'app port'))}`;
  status.tooltip = t('PicBrnCraft: clic para programar el HEX actual', 'PicBrnCraft: click to program the current HEX');
  status.command = 'k150.program';
  status.show();
  flashItem.text = `$(zap) ${t('Grabar', 'Program')}`;
  flashItem.tooltip = t('PicBrnCraft: grabar el .hex ya compilado del archivo activo (no compila)', 'PicBrnCraft: program the already built .hex of the active file (does not build)');
  flashItem.command = 'k150.flash';
  flashItem.show();
  // «Grabar y compilar» necesita PyxPic, que es quien compila: el botón solo sale si está instalada.
  buildItem.text = `$(tools) ${t('Grabar y compilar', 'Build and program')}`;
  buildItem.tooltip = t('PicBrnCraft: compilar con PyxPic y grabar el resultado en el PIC', 'PicBrnCraft: build with PyxPic and program the result into the PIC');
  buildItem.command = 'k150.buildAndFlash';
  if (pyxpicExtension()) buildItem.show();
  else buildItem.hide();
}

const PYXPIC_ID = 'pyxpic.pyxpic-ide';

function pyxpicExtension() {
  return vscode.extensions.getExtension(PYXPIC_ID);
}

/** El .hex ya compilado de un fuente C o ensamblador: junto al fuente o en su carpeta build/ (o la del proyecto). */
function builtHexOf(source) {
  const dir = path.dirname(source);
  const name = path.basename(source).replace(/\.[^.\/]+$/, '.hex');
  const folders = [dir, path.join(dir, 'build'), path.join(path.dirname(dir), 'build')];
  return folders.map((f) => path.join(f, name)).concat(folders.map((f) => path.join(f, 'main.hex'))).find((f) => fs.existsSync(f));
}

/** Grabar: el .hex ya compilado del archivo activo (o el .hex abierto), sin compilar. */
async function flash(uri, options) {
  const file = uri?.fsPath || vscode.window.activeTextEditor?.document.uri.fsPath;
  if (!file || /\.hex$/i.test(file)) return program(uri, options);
  if (/\.(py|bas)$/i.test(file)) return programPyxPic(uri, options);
  if (/\.(c|s|asm)$/i.test(file)) {
    const document = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === file);
    if (document?.isDirty && !(await document.save())) return;
    const hex = builtHexOf(file);
    if (!hex) {
      vscode.window.showErrorMessage(t('PicBrnCraft: no hay un .hex compilado de este programa. Use «Grabar y compilar».', 'PicBrnCraft: there is no built .hex for this program. Use “Build and program”.'));
      return;
    }
    return programPyxPic(uri, { ...options, hex });
  }
  return program(uri, options);
}

/** Grabar y compilar: compila con PyxPic y, si no hay errores, PyxPic le pide a esta extensión que grabe. */
async function buildAndFlash() {
  const pyx = pyxpicExtension();
  if (!pyx) {
    const install = t('Ver PyxPic IDE', 'View PyxPic IDE');
    const pick = await vscode.window.showErrorMessage(
      t('PicBrnCraft: «Grabar y compilar» necesita la extensión PyxPic IDE, que es la que compila. «Grabar» sí funciona con un .hex ya compilado.', 'PicBrnCraft: “Build and program” needs the PyxPic IDE extension, which does the building. “Program” still works with an already built .hex.'),
      install
    );
    if (pick === install) vscode.commands.executeCommand('workbench.extensions.search', PYXPIC_ID);
    return;
  }
  if (!pyx.isActive) await pyx.activate();
  await vscode.commands.executeCommand('pyxpic.buildAndFlash');
}

/** Ejecuta la CLI y devuelve el último objeto {type:"result"}. */
function runCli(args, title) {
  return vscode.window.withProgress(
    { location: vscode.ProgressLocation.Notification, title, cancellable: true },
    (progress, token) =>
      new Promise((resolve) => {
        output.appendLine(`> ${exePath()} cli ${args.join(' ')}`);
        const child = cp.spawn(exePath(), ['cli', ...args], cliOptions());
        token.onCancellationRequested(() => child.kill());
        let last = 0;
        let result = null;
        let buffer = '';
        child.stdout.on('data', (d) => {
          buffer += d.toString();
          let i;
          while ((i = buffer.indexOf('\n')) >= 0) {
            const line = buffer.slice(0, i).trim();
            buffer = buffer.slice(i + 1);
            if (!line) continue;
            let msg;
            try { msg = JSON.parse(line); } catch { output.appendLine(line); continue; }
            if (msg.type === 'progress') {
              progress.report({ increment: Math.max(0, msg.percent - last), message: msg.text });
              last = Math.max(last, msg.percent);
            } else if (msg.type === 'log') {
              output.appendLine(msg.text);
            } else if (msg.type === 'result') {
              result = msg;
            }
          }
        });
        child.stderr.on('data', (d) => output.append(d.toString()));
        child.on('error', (e) => {
          resolve({ ok: false, message: t(`No se pudo ejecutar ${exePath()}: ${e.message}. Configure k150.executablePath.`, `Could not run ${exePath()}: ${e.message}. Set k150.executablePath.`) });
        });
        child.on('close', () => resolve(result || { ok: false, message: t('La orden terminó sin resultado', 'The command ended without a result') }));
      })
  );
}

function report(res) {
  if (res.ok) {
    output.appendLine(`✔ ${res.message || t('listo', 'done')}`);
    vscode.window.showInformationMessage(`PicBrnCraft: ${res.message || t('listo', 'done')}`);
  } else {
    output.appendLine(`✖ ${res.message}`);
    output.show(true);
    vscode.window.showErrorMessage(`PicBrnCraft: ${res.message}`);
  }
}

/** Busca el .hex del archivo activo (mismo nombre que el .asm/.c) o pregunta. */
async function findHex(uri) {
  if (uri && uri.fsPath && /\.hex$/i.test(uri.fsPath)) return uri.fsPath;
  const ed = vscode.window.activeTextEditor;
  if (ed) {
    const f = ed.document.fileName;
    if (/\.hex$/i.test(f)) return f;
    const base = f.replace(/\.[^.\\/]+$/, '');
    for (const cand of [base + '.hex', base + '.HEX']) {
      if (fs.existsSync(cand)) return cand;
    }
    const dir = path.dirname(f);
    const hexes = fs.existsSync(dir) ? fs.readdirSync(dir).filter((n) => /\.hex$/i.test(n)) : [];
    if (hexes.length === 1) return path.join(dir, hexes[0]);
  }
  const pick = await vscode.window.showOpenDialog({ filters: { [t('Archivo HEX', 'HEX file')]: ['hex', 'HEX'] }, canSelectMany: false });
  return pick && pick[0] ? pick[0].fsPath : undefined;
}

async function program(uri, options) {
  const hex = await findHex(uri);
  if (hex) await programHex(hex, chipFrom(options));
}

async function programHex(hex, chip) {
  const args = commonArgs(chip);
  if (!cfg().get('verifyAfterProgram')) args.push('--no-verify');
  if (!cfg().get('eraseBeforeProgram')) args.push('--no-erase');
  const title = t(`PicBrnCraft: programando ${path.basename(hex)}`, `PicBrnCraft: programming ${path.basename(hex)}`);
  const extra = [];
  let res = await runCli(['program', ...args, hex], title);
  for (;;) {
    // 16F88x: la placa no graba CONFIG2; la CLI se niega hasta que se acepte expresamente.
    if (!res.ok && res.needs_config2 && !extra.includes('--accept-config2')) {
      const go = t('Programar de todos modos', 'Program anyway');
      const pick = await vscode.window.showWarningMessage(`PicBrnCraft: ${res.message}`, { modal: true }, go);
      if (pick !== go) {
        output.appendLine(t('Programación cancelada: CONFIG2 no se puede grabar', 'Programming cancelled: CONFIG2 cannot be written'));
        return;
      }
      extra.push('--accept-config2');
    } else if (!res.ok && res.needs_hex && !extra.includes('--accept-mismatch')) {
      const go = t('Programar de todos modos', 'Program anyway');
      const pick = await vscode.window.showWarningMessage(`PicBrnCraft: ${res.message}`, { modal: true }, go);
      if (pick !== go) {
        output.appendLine(t('Programación cancelada: el .hex parece de otro PIC', 'Programming cancelled: the .hex looks built for another PIC'));
        return;
      }
      extra.push('--accept-mismatch');
    } else if (!res.ok && res.needs_untested && !extra.includes('--accept-untested')) {
      if (!(await acceptUntested(res))) return;
      extra.push('--accept-untested');
    } else if (!res.ok && res.needs_id && !extra.includes('--accept-id')) {
      // El chip del zócalo no es el elegido: no se tocó nada.
      if (!(await acceptOtherChip(res, t('Programar de todos modos', 'Program anyway')))) return;
      extra.push('--accept-id');
    } else {
      break;
    }
    res = await runCli(['program', ...args, ...extra, hex], title);
  }
  report(res);
}

/** Chip nunca borrado ni programado con el PICkit 3: se pide permiso. */
async function acceptUntested(res) {
  const go = t('Continuar', 'Continue');
  return (await vscode.window.showWarningMessage(`PicBrnCraft: ${res.message}`, { modal: true }, go)) === go;
}

/** El ID del chip no es el del chip elegido: muestra lo que dijo la CLI (y a qué chips corresponde ese ID) y pregunta. */
async function acceptOtherChip(res, go) {
  const like = Array.isArray(res.looks_like) && res.looks_like.length ? t(` Ese ID es el de: ${res.looks_like.join(', ')}.`, ` That ID belongs to: ${res.looks_like.join(', ')}.`) : '';
  const pick = await vscode.window.showWarningMessage(`PicBrnCraft: ${res.message}.${like}`, { modal: true }, go);
  if (pick !== go) {
    output.appendLine(t('Cancelado: el chip del zócalo no es el elegido', 'Cancelled: the chip in the socket is not the selected one'));
    return false;
  }
  return true;
}

/** Lo llama PyxPic: graba el .hex compilado del programa (`options.hex` o el que se encuentre) en su PIC, con confirmación. */
async function programPyxPic(uri, options) {
  const active = vscode.window.activeTextEditor?.document;
  const source = uri?.fsPath || active?.uri.fsPath;
  // para C y ensamblador no se busca el .hex: hay que recibirlo
  const given = typeof options?.hex === 'string';
  if (!source || !(/\.(py|bas)$/i.test(source) || (given && /\.(c|s|asm)$/i.test(source)))) {
    vscode.window.showErrorMessage(t('PicBrnCraft: abra el programa PyxPic (.py o .bas); para C o ensamblador, compile y grabe el .hex.', 'PicBrnCraft: open the PyxPic program (.py or .bas); for C or assembly, build and program the .hex.'));
    return;
  }
  const document = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === source);
  if (document?.isDirty && !(await document.save())) return;
  const asked = typeof options?.hex === 'string' && fs.existsSync(options.hex);
  const found = asked ? [{ hex: options.hex, chip: chipFrom(options) }] : pyxpic.candidates(source);
  if (!found.length) {
    vscode.window.showErrorMessage(t('PicBrnCraft: no hay un .hex compilado de este programa. Use antes «PyxPic: Compilar».', 'PicBrnCraft: there is no compiled .hex for this program. Run “PyxPic: Build” first.'));
    return;
  }
  let pick = found[0];
  if (found.length > 1) {
    const items = found.map((c) => ({ label: c.target, description: c.chip, detail: c.hex, candidate: c }));
    const chosen = await vscode.window.showQuickPick(items, { placeHolder: t('¿Qué perfil se graba?', 'Which target should be programmed?') });
    if (!chosen) return;
    pick = chosen.candidate;
  }
  const chip = chipFrom(options) || pick.chip || cfg().get('chip') || '16F887';
  const where = cfg().get('simulate')
    ? t('el programador simulado', 'the simulated programmer')
    : t(`la placa (${cfg().get('port') || 'conexión guardada en la app'})`, `the board (${cfg().get('port') || 'connection saved in the app'})`);
  const stale = pyxpic.isStale(source, pick.hex)
    ? t('\n\nATENCIÓN: el código cambió después de generar este .hex. Compile de nuevo si quiere grabar los cambios.',
      '\n\nWARNING: the code changed after this .hex was built. Build again if you want the changes.')
    : '';
  const write = t('Grabar', 'Program');
  const setFuses = t('Configurar fusibles…', 'Set up fuses…');
  for (;;) {
    const fuses = savedFuses(chip);
    const fusesText = fuses ? t(`del proyecto (${fuses})`, `from the project (${fuses})`) : t('los del HEX', 'the ones in the HEX');
    const ok = await vscode.window.showWarningMessage(
      t(`¿Grabar ${path.basename(pick.hex)} en un PIC${chip}?`, `Program ${path.basename(pick.hex)} into a PIC${chip}?`),
      { modal: true, detail: `${pick.hex}\n${t('Destino', 'Target')}: ${where}.\n${t('Fusibles', 'Fuses')}: ${fusesText}.${stale}` },
      write,
      setFuses
    );
    if (ok === setFuses) { await configureFuses(undefined, { chip }); continue; }
    if (ok === write) await programHex(pick.hex, chip);
    return;
  }
}

/** Opción vigente de un fusible dentro de la palabra: la que coincide en los bits en que se distinguen sus opciones. */
function fuseMask(list) {
  const base = parseInt(list.options[0].value, 16);
  return list.options.reduce((m, o) => m | (parseInt(o.value, 16) ^ base), 0);
}

function currentOption(list, word) {
  const mask = fuseMask(list);
  return list.options.find((o) => (parseInt(o.value, 16) & mask) === (word & mask));
}

/** Elegir cada fusible del chip y guardarlo en el proyecto (`k150.fuses` del área de trabajo); al grabar se usa en vez del HEX. */
async function configureFuses(_uri, options) {
  const chip = chipFrom(options) || cfg().get('chip');
  const res = await runJson(['chip', chip, ...(cfg().get('cidPath') ? ['--cid', cfg().get('cidPath')] : [])]);
  if (!res.ok) return report(res);
  const blank = res.fuse_blank.map((w) => parseInt(w, 16));
  let words = (savedFuses(res.name) || '').split(/[\s,]+/).filter(Boolean).map((w) => parseInt(w, 16));
  if (words.length !== blank.length || words.some(Number.isNaN)) words = blank.slice(); // sin lo guardado, se parte de un chip recién borrado
  const hex = (w) => w.toString(16).toUpperCase().padStart(4, '0');
  for (;;) {
    const items = [
      { label: `$(save) ${t('Guardar en el proyecto', 'Save in the project')}`, description: words.map(hex).join(' '), action: 'save' },
      { label: `$(discard) ${t('Usar los fusibles del HEX (quitar lo guardado)', 'Use the HEX fuses (remove what is saved)')}`, action: 'clear' },
      ...res.lists.map((list) => ({ label: label(list.name, language()), description: label(currentOption(list, words[list.fuse - 1])?.name || '?', language()), list })),
    ];
    const pick = await vscode.window.showQuickPick(items, {
      placeHolder: t(`Fusibles del PIC${res.name}: elija uno para cambiarlo`, `PIC${res.name} fuses: pick one to change it`),
    });
    if (!pick) return;
    if (pick.action === 'save' || pick.action === 'clear') {
      if (!vscode.workspace.workspaceFolders?.length) {
        vscode.window.showErrorMessage(t('PicBrnCraft: abra la carpeta del proyecto para guardar ahí la configuración.', 'PicBrnCraft: open the project folder to save the configuration there.'));
        return;
      }
      const map = { ...(cfg().get('fuses') || {}) };
      if (pick.action === 'save') map[res.name.toUpperCase()] = words.map(hex).join(' ');
      else delete map[res.name.toUpperCase()];
      await cfg().update('fuses', map, vscode.ConfigurationTarget.Workspace);
      vscode.window.showInformationMessage(pick.action === 'save'
        ? t(`PicBrnCraft: fusibles de PIC${res.name} guardados en el proyecto (${words.map(hex).join(' ')}).`, `PicBrnCraft: PIC${res.name} fuses saved in the project (${words.map(hex).join(' ')}).`)
        : t(`PicBrnCraft: se grabarán los fusibles del HEX en PIC${res.name}.`, `PicBrnCraft: the HEX fuses will be programmed into PIC${res.name}.`));
      return;
    }
    const list = pick.list;
    const mask = fuseMask(list);
    const now = currentOption(list, words[list.fuse - 1]);
    const choice = await vscode.window.showQuickPick(
      list.options.map((o) => ({ label: label(o.name, language()), description: o.value, picked: o === now, option: o })),
      { placeHolder: label(list.name, language()) }
    );
    if (choice) {
      const i = list.fuse - 1;
      words[i] = ((words[i] & ~mask) | (parseInt(choice.option.value, 16) & mask)) & 0xffff;
    }
  }
}

async function verify(uri, options) {
  const hex = await findHex(uri);
  if (!hex) return;
  report(await runCli(['verify', ...commonArgs(chipFrom(options)), hex], t(`PicBrnCraft: verificando ${path.basename(hex)}`, `PicBrnCraft: verifying ${path.basename(hex)}`)));
}

async function read(_uri, options) {
  const target = await vscode.window.showSaveDialog({ filters: { [t('Archivo HEX', 'HEX file')]: ['hex'] }, saveLabel: t('Guardar lectura', 'Save dump') });
  if (!target) return;
  const res = await runCli(['read', ...commonArgs(chipFrom(options)), target.fsPath], t('PicBrnCraft: leyendo chip', 'PicBrnCraft: reading chip'));
  report(res);
  if (res.ok) vscode.window.showTextDocument(target);
}

function simple(order, title) {
  return async (_uri, options) => report(await runCli([order, ...commonArgs(chipFrom(options))], title));
}

async function erase(_uri, options) {
  const chip = chipFrom(options) || cfg().get('chip') || '16F887';
  const remove = t('Borrar', 'Erase');
  const question = t(`¿Borrar el PIC${chip}? Se pierde lo que tenga grabado.`, `Erase the PIC${chip}? Whatever it holds is lost.`);
  const ok = await vscode.window.showWarningMessage(question, { modal: true }, remove);
  if (ok !== remove) return;
  const title = t('PicBrnCraft: borrando chip', 'PicBrnCraft: erasing chip');
  const extra = [];
  let res = await runCli(['erase', ...commonArgs(chip)], title);
  if (!res.ok && res.needs_untested) {
    if (!(await acceptUntested(res))) return;
    extra.push('--accept-untested');
    res = await runCli(['erase', ...commonArgs(chip), ...extra], title);
  }
  if (!res.ok && res.needs_id) {
    if (!(await acceptOtherChip(res, t('Borrar de todos modos', 'Erase anyway')))) return;
    res = await runCli(['erase', ...commonArgs(chip), ...extra, '--accept-id'], title);
  }
  report(res);
}

function runJson(args) {
  return new Promise((resolve) => {
    cp.execFile(exePath(), ['cli', ...args, '--json'], cliOptions({ maxBuffer: 16 * 1024 * 1024 }), (err, stdout) => {
      const line = (stdout || '').trim().split('\n').pop();
      try { resolve(JSON.parse(line)); } catch { resolve({ ok: false, message: err ? err.message : t('sin respuesta', 'no reply') }); }
    });
  });
}

async function selectChip() {
  const extra = cfg().get('cidPath') ? ['--cid', cfg().get('cidPath')] : [];
  const res = await runJson(['chips', ...extra]);
  if (!res.ok) return report(res);
  // Cada programador tiene su lista: el PICkit 3, los que sabe manejar; el K150, los visibles que no son solo suyos.
  const chips = res.chips.filter((c) => (cfg().get('pickit3') ? c.pickit3 : c.include));
  const items = chips.map((c) => ({
    label: c.name,
    description: `ROM ${c.rom} · EEPROM ${c.eeprom} · ${c.core}`,
    detail: c.socket === '0pin' ? t('solo ICSP', 'ICSP only') : `${t('zócalo', 'socket')} ${c.socket}${c.flash ? '' : ' · OTP'}`,
  }));
  const pick = await vscode.window.showQuickPick(items, { placeHolder: t(`Chip (${chips.length} desde ${res.source})`, `Chip (${chips.length} from ${res.source})`), matchOnDescription: true });
  if (pick) {
    await saveSetting('chip', pick.label);
    updateStatus();
  }
}

async function selectPort() {
  const res = await runJson(['ports']);
  const details = res.details || (res.ports || []).map((p) => ({ port: p, chip: '', advice: '' }));
  const ports = details.map((p) => ({ label: p.port, description: p.chip, detail: p.advice }));
  const simulator = t('SIMULADOR', 'SIMULATOR');
  ports.push({ label: simulator, description: t('sin placa', 'no board') });
  const pick = await vscode.window.showQuickPick(ports, { placeHolder: t('Puerto del K150', 'K150 port') });
  if (!pick) return;
  if (pick.label === simulator) {
    await saveSetting('simulate', true);
  } else {
    await saveSetting('simulate', false);
    await saveSetting('port', pick.label);
  }
  updateStatus();
}

async function showFuses(_uri, options) {
  const extra = cfg().get('cidPath') ? ['--cid', cfg().get('cidPath')] : [];
  const res = await runJson(['chip', chipFrom(options) || cfg().get('chip'), ...extra]);
  if (!res.ok) return report(res);
  // una sola pestaña: pedir otro chip la actualiza
  if (!fusesPanel) {
    fusesPanel = vscode.window.createWebviewPanel('k150.fuses', t('Fusibles', 'Fuses'), vscode.ViewColumn.Beside, {});
    fusesPanel.onDidDispose(() => { fusesPanel = undefined; });
  }
  fusesPanel.title = `${t('Fusibles', 'Fuses')} PIC${res.name}`;
  fusesPanel.webview.html = fusesHtml(res, language());
  fusesPanel.reveal(undefined, true);
}

// Los registros de diagnóstico (uno por ejecución) los escribe PicBrnCraft en %APPDATA%.
function logsDir() {
  return path.join(process.env.APPDATA || path.join(require('os').homedir(), 'AppData', 'Roaming'), 'PicBrnCraft', 'logs');
}

async function openLogs() {
  const dir = logsDir();
  fs.mkdirSync(dir, { recursive: true });
  await vscode.env.clipboard.writeText(dir);
  output.appendLine(t('Registros de diagnóstico: ', 'Diagnostics logs: ') + dir + t(' (ruta copiada)', ' (path copied)'));
  await vscode.env.openExternal(vscode.Uri.file(dir));
}

function openApp() {
  cp.spawn(exePath(), [], { detached: true, stdio: 'ignore', windowsHide: false }).unref();
}

function activate(context) {
  setLanguage(vscode.env.language);
  bundled = path.join(context.extensionPath, 'bin', 'PicBrnCraft.exe');
  output = vscode.window.createOutputChannel('PicBrnCraft');
  status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  flashItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 49);
  buildItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 48);
  updateStatus();
  const reg = (id, fn) => context.subscriptions.push(vscode.commands.registerCommand(id, fn));
  reg('k150.program', program);
  reg('k150.programPyxPic', programPyxPic);
  reg('k150.flash', flash);
  reg('k150.configureFuses', configureFuses);
  reg('k150.buildAndFlash', buildAndFlash);
  reg('k150.verify', verify);
  reg('k150.read', read);
  reg('k150.erase', erase);
  reg('k150.blank', simple('blank', t('PicBrnCraft: comprobando blanco', 'PicBrnCraft: blank check')));
  reg('k150.info', simple('info', t('PicBrnCraft: leyendo ID', 'PicBrnCraft: reading ID')));
  reg('k150.voltageTest', async (_uri, options) => {
    const turnOn = t('Encender', 'Turn on');
    const warning = t('Saque el chip del zócalo: se encenderán VCC y VPP 10 s para medirlos.', 'Remove the chip from the socket: VCC and VPP will be on for 10 s so you can measure them.');
    const ok = await vscode.window.showWarningMessage(warning, { modal: true }, turnOn);
    const title = t('PicBrnCraft: voltajes encendidos (mida ahora)', 'PicBrnCraft: voltages on (measure now)');
    if (ok === turnOn) report(await runCli(['vtest', ...commonArgs(chipFrom(options)), '--seconds', '10'], title));
  });
  reg('k150.selectChip', selectChip);
  reg('k150.selectPort', selectPort);
  reg('k150.showFuses', showFuses);
  reg('k150.openApp', openApp);
  reg('k150.openLogs', openLogs);
  output.appendLine(t('Registros de diagnóstico: ', 'Diagnostics logs: ') + logsDir());
  context.subscriptions.push(output, status, flashItem, buildItem, vscode.extensions.onDidChange(updateStatus));
  context.subscriptions.push(vscode.workspace.onDidChangeConfiguration((e) => e.affectsConfiguration('k150') && updateStatus()));
}

function deactivate() {}

module.exports = { activate, deactivate };

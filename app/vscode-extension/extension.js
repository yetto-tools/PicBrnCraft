// Extensión de VS Code para el programador PIC K150.
// Extensión de PicBrnCraft. Llama a `PicBrnCraft cli <orden> --json` y muestra el avance y el resultado.
const vscode = require('vscode');
const cp = require('child_process');
const path = require('path');
const fs = require('fs');
const pyxpic = require('./pyxpic');
const { t, setLanguage, language } = require('./i18n');
const { fusesHtml } = require('./fuses');

let fusesPanel;
let output;
let status;
let bundled; // PicBrnCraft.exe incluido en la extensión

function cfg() {
  return vscode.workspace.getConfiguration('k150');
}

function exePath() {
  const p = cfg().get('executablePath');
  if (p && p.trim()) return p.trim();
  return bundled && fs.existsSync(bundled) ? bundled : 'PicBrnCraft';
}

function commonArgs(chip) {
  const c = cfg();
  const args = ['--json', '--chip', chip || c.get('chip') || '16F887', '--baud', String(c.get('baud') || 19200)];
  if (c.get('port')) args.push('--port', c.get('port'));
  if (c.get('cidPath')) args.push('--cid', c.get('cidPath'));
  if (c.get('simulate')) args.push('--sim');
  if (c.get('usbDirect')) args.push('--usb');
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
  let res = await runCli(['program', ...args, hex], title);
  // 16F88x: la placa no graba CONFIG2; la CLI se niega hasta que se acepte expresamente.
  if (!res.ok && res.needs_config2) {
    const go = t('Programar de todos modos', 'Program anyway');
    const pick = await vscode.window.showWarningMessage(`PicBrnCraft: ${res.message}`, { modal: true }, go);
    if (pick !== go) {
      output.appendLine(t('Programación cancelada: CONFIG2 no se puede grabar', 'Programming cancelled: CONFIG2 cannot be written'));
      return;
    }
    res = await runCli(['program', ...args, '--accept-config2', hex], title);
  }
  report(res);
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
  const ok = await vscode.window.showWarningMessage(
    t(`¿Grabar ${path.basename(pick.hex)} en un PIC${chip}?`, `Program ${path.basename(pick.hex)} into a PIC${chip}?`),
    { modal: true, detail: `${pick.hex}\n${t('Destino', 'Target')}: ${where}.${stale}` },
    write
  );
  if (ok === write) await programHex(pick.hex, chip);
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
  if (ok === remove) await simple('erase', t('PicBrnCraft: borrando chip', 'PicBrnCraft: erasing chip'))(undefined, { chip });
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
  const items = res.chips.map((c) => ({
    label: c.name,
    description: `ROM ${c.rom} · EEPROM ${c.eeprom} · ${c.core}`,
    detail: c.socket === '0pin' ? t('solo ICSP', 'ICSP only') : `${t('zócalo', 'socket')} ${c.socket}${c.flash ? '' : ' · OTP'}`,
  }));
  const pick = await vscode.window.showQuickPick(items, { placeHolder: t(`Chip (${res.chips.length} desde ${res.source})`, `Chip (${res.chips.length} from ${res.source})`), matchOnDescription: true });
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

function openApp() {
  cp.spawn(exePath(), [], { detached: true, stdio: 'ignore', windowsHide: false }).unref();
}

function activate(context) {
  setLanguage(vscode.env.language);
  bundled = path.join(context.extensionPath, 'bin', 'PicBrnCraft.exe');
  output = vscode.window.createOutputChannel('PicBrnCraft');
  status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  updateStatus();
  const reg = (id, fn) => context.subscriptions.push(vscode.commands.registerCommand(id, fn));
  reg('k150.program', program);
  reg('k150.programPyxPic', programPyxPic);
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
  context.subscriptions.push(output, status);
  context.subscriptions.push(vscode.workspace.onDidChangeConfiguration((e) => e.affectsConfiguration('k150') && updateStatus()));
}

function deactivate() {}

module.exports = { activate, deactivate };

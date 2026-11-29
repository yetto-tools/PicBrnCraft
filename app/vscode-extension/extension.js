// Extensión de VS Code para el programador PIC K150.
// Extensión de PicBrnCraft. Llama a `PicBrnCraft cli <orden> --json` y muestra el avance y el resultado.
const vscode = require('vscode');
const cp = require('child_process');
const path = require('path');
const fs = require('fs');

let output;
let status;

function cfg() {
  return vscode.workspace.getConfiguration('k150');
}

function exePath() {
  const p = cfg().get('executablePath');
  return p && p.trim() ? p.trim() : 'PicBrnCraft';
}

function commonArgs() {
  const c = cfg();
  const args = ['--json', '--chip', c.get('chip') || '16F887', '--baud', String(c.get('baud') || 19200)];
  if (c.get('port')) args.push('--port', c.get('port'));
  if (c.get('cidPath')) args.push('--cid', c.get('cidPath'));
  if (c.get('simulate')) args.push('--sim');
  if (c.get('usbDirect')) args.push('--usb');
  if (c.get('powerSequence')) args.push('--power', c.get('powerSequence'));
  if (c.get('programDelay')) args.push('--delay', String(c.get('programDelay')));
  return args;
}

/** Guarda en el área de trabajo; sin carpeta abierta, en los ajustes de usuario. */
function saveSetting(key, value) {
  const target = vscode.workspace.workspaceFolders ? vscode.ConfigurationTarget.Workspace : vscode.ConfigurationTarget.Global;
  return cfg().update(key, value, target);
}

function updateStatus() {
  const c = cfg();
  status.text = `$(circuit-board) ${c.get('chip')} @ ${c.get('simulate') ? 'SIM' : (c.get('port') || 'puerto app')}`;
  status.tooltip = 'PicBrnCraft: clic para programar el HEX actual';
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
        const child = cp.spawn(exePath(), ['cli', ...args], { windowsHide: true });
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
          resolve({ ok: false, message: `No se pudo ejecutar ${exePath()}: ${e.message}. Configure k150.executablePath.` });
        });
        child.on('close', () => resolve(result || { ok: false, message: 'La orden terminó sin resultado' }));
      })
  );
}

function report(res) {
  if (res.ok) {
    output.appendLine(`✔ ${res.message || 'listo'}`);
    vscode.window.showInformationMessage(`PicBrnCraft: ${res.message || 'listo'}`);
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
  const pick = await vscode.window.showOpenDialog({ filters: { 'Archivo HEX': ['hex', 'HEX'] }, canSelectMany: false });
  return pick && pick[0] ? pick[0].fsPath : undefined;
}

async function program(uri) {
  const hex = await findHex(uri);
  if (!hex) return;
  const args = [...commonArgs()];
  if (!cfg().get('verifyAfterProgram')) args.push('--no-verify');
  if (!cfg().get('eraseBeforeProgram')) args.push('--no-erase');
  report(await runCli(['program', ...args, hex], `PicBrnCraft: programando ${path.basename(hex)}`));
}

async function verify(uri) {
  const hex = await findHex(uri);
  if (!hex) return;
  report(await runCli(['verify', ...commonArgs(), hex], `PicBrnCraft: verificando ${path.basename(hex)}`));
}

async function read() {
  const target = await vscode.window.showSaveDialog({ filters: { 'Archivo HEX': ['hex'] }, saveLabel: 'Guardar lectura' });
  if (!target) return;
  const res = await runCli(['read', ...commonArgs(), target.fsPath], 'PicBrnCraft: leyendo chip');
  report(res);
  if (res.ok) vscode.window.showTextDocument(target);
}

function simple(order, title) {
  return async () => report(await runCli([order, ...commonArgs()], title));
}

function runJson(args) {
  return new Promise((resolve) => {
    cp.execFile(exePath(), ['cli', ...args, '--json'], { windowsHide: true, maxBuffer: 16 * 1024 * 1024 }, (err, stdout) => {
      const line = (stdout || '').trim().split('\n').pop();
      try { resolve(JSON.parse(line)); } catch { resolve({ ok: false, message: err ? err.message : 'sin respuesta' }); }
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
    detail: c.socket === '0pin' ? 'solo ICSP' : `zócalo ${c.socket}${c.flash ? '' : ' · OTP'}`,
  }));
  const pick = await vscode.window.showQuickPick(items, { placeHolder: `Chip (${res.chips.length} desde ${res.source})`, matchOnDescription: true });
  if (pick) {
    await saveSetting('chip', pick.label);
    updateStatus();
  }
}

async function selectPort() {
  const res = await runJson(['ports']);
  const details = res.details || (res.ports || []).map((p) => ({ port: p, chip: '', advice: '' }));
  const ports = details.map((p) => ({ label: p.port, description: p.chip, detail: p.advice }));
  ports.push({ label: 'SIMULADOR', description: 'sin placa' });
  const pick = await vscode.window.showQuickPick(ports, { placeHolder: 'Puerto del K150' });
  if (!pick) return;
  if (pick.label === 'SIMULADOR') {
    await saveSetting('simulate', true);
  } else {
    await saveSetting('simulate', false);
    await saveSetting('port', pick.label);
  }
  updateStatus();
}

async function showFuses() {
  const extra = cfg().get('cidPath') ? ['--cid', cfg().get('cidPath')] : [];
  const res = await runJson(['chip', cfg().get('chip'), ...extra]);
  if (!res.ok) return report(res);
  output.clear();
  output.appendLine(`${res.name}: ROM ${res.rom} palabras, EEPROM ${res.eeprom} bytes, núcleo ${res.core}, ID ${res.chip_id}`);
  output.appendLine(`Fusibles en blanco: ${res.fuse_blank.join(' ')}`);
  for (const l of res.lists) {
    output.appendLine(`  FUSE${l.fuse} ${l.name}: ${l.options.map((o) => `${o.name}=${o.value}`).join(', ')}`);
  }
  output.show(true);
}

function openApp() {
  cp.spawn(exePath(), [], { detached: true, stdio: 'ignore', windowsHide: false }).unref();
}

function activate(context) {
  output = vscode.window.createOutputChannel('PicBrnCraft');
  status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  updateStatus();
  const reg = (id, fn) => context.subscriptions.push(vscode.commands.registerCommand(id, fn));
  reg('k150.program', program);
  reg('k150.verify', verify);
  reg('k150.read', read);
  reg('k150.erase', simple('erase', 'PicBrnCraft: borrando chip'));
  reg('k150.blank', simple('blank', 'PicBrnCraft: comprobando blanco'));
  reg('k150.info', simple('info', 'PicBrnCraft: leyendo ID'));
  reg('k150.voltageTest', async () => {
    const ok = await vscode.window.showWarningMessage('Saque el chip del zócalo: se encenderán VCC y VPP 10 s para medirlos.', { modal: true }, 'Encender');
    if (ok) report(await runCli(['vtest', ...commonArgs(), '--seconds', '10'], 'PicBrnCraft: voltajes encendidos (mida ahora)'));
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

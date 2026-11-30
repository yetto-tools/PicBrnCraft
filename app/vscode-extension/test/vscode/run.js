'use strict';

// Pruebas dentro de un VS Code real, con perfil, ajustes y %APPDATA% temporales y siempre con el programador SIMULADO:
//   cargo build --release   (en app/)   &&   npm run test:vscode   (en app/vscode-extension/)
// Usa el VS Code instalado (o VSCODE_EXE). Copia el ejecutable a bin/ mientras duran, como en el .vsix.

const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawnSync } = require('child_process');

const extension = path.resolve(__dirname, '../..');
const built = path.resolve(extension, '../target/release/PicBrnCraft.exe');
const code = [
  process.env.VSCODE_EXE,
  process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, 'Programs', 'Microsoft VS Code', 'Code.exe'),
  process.env.ProgramFiles && path.join(process.env.ProgramFiles, 'Microsoft VS Code', 'Code.exe'),
].find((candidate) => candidate && fs.existsSync(candidate));

if (!code) throw new Error('no se encontró VS Code: indique VSCODE_EXE');
if (!fs.existsSync(built)) throw new Error('compile antes: cargo build --release');

const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'picbrn en vscode '));
const userData = path.join(temp, 'perfil');
const appData = path.join(temp, 'appdata');
const files = path.join(temp, 'mis archivos');
const results = path.join(temp, 'resultados.txt');
for (const dir of [path.join(userData, 'User'), appData, files]) fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(userData, 'User', 'settings.json'), JSON.stringify({ 'k150.simulate': true, 'telemetry.telemetryLevel': 'off' }));

const bin = path.join(extension, 'bin');
const had = fs.existsSync(bin);
fs.mkdirSync(bin, { recursive: true });
fs.copyFileSync(built, path.join(bin, 'PicBrnCraft.exe'));

const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(ELECTRON_|VSCODE_)/.test(name)));
let run;
try {
  // sin carpeta abierta a propósito: así se prueba que los ajustes se guardan igualmente
  run = spawnSync(
    code,
    [
      `--extensionDevelopmentPath=${extension}`,
      `--extensionTestsPath=${path.join(__dirname, 'suite.js')}`,
      `--user-data-dir=${userData}`,
      `--extensions-dir=${path.join(temp, 'extensiones')}`,
      '--disable-workspace-trust',
      '--skip-welcome',
      '--skip-release-notes',
      '--disable-gpu',
    ],
    { env: { ...env, PICBRNCRAFT_LANG: 'es', APPDATA: appData, PICBRN_TEST_FILES: files, PICBRN_TEST_RESULTS: results }, stdio: 'ignore', timeout: 240000 }
  );
} finally {
  if (!had) fs.rmSync(bin, { recursive: true, force: true });
}

console.log(fs.existsSync(results) ? fs.readFileSync(results, 'utf8') : 'VS Code no llegó a ejecutar las pruebas');
process.exit(run.status === 0 ? 0 : 1);

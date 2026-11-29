# Prueba el instalador en una máquina desechable (CI): instala, comprueba y desinstala.
# Cambia el PATH del usuario mientras dura; no lo ejecute en su equipo.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Solo para CI' }

$setup = Get-ChildItem "$PSScriptRoot/../../dist/PicBrnCraft-*-setup.exe" | Select-Object -First 1
$dir = Join-Path $env:RUNNER_TEMP 'PicBrnCraft'
$opciones = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

$p = Start-Process $setup.FullName -ArgumentList ($opciones + '/CURRENTUSER' + "/DIR=$dir" + '/TASKS=path') -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "El instalador terminó con código $($p.ExitCode)" }
if (-not (Test-Path "$dir/PicBrnCraft.exe")) { throw 'No se instaló PicBrnCraft.exe' }
if (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -notcontains $dir) { throw 'No quedó en el PATH' }

# El .exe release no tiene consola: la salida solo llega redirigida.
$salida = & "$dir/PicBrnCraft.exe" cli chips --json | Out-String
if (-not ($salida | ConvertFrom-Json).ok) { throw "La CLI instalada falló: $salida" }

$p = Start-Process "$dir/unins000.exe" -ArgumentList $opciones -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "El desinstalador terminó con código $($p.ExitCode)" }
# unins000 se relanza desde %TEMP% y puede tardar un momento en terminar.
for ($i = 0; $i -lt 30 -and (Test-Path "$dir/PicBrnCraft.exe"); $i++) { Start-Sleep 1 }
if (Test-Path "$dir/PicBrnCraft.exe") { throw 'No se desinstaló' }
Start-Sleep 2
if (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -contains $dir) { throw 'Sigue en el PATH' }
Write-Host 'Instalador correcto'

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

# Actualizar con el programa en uso (como cuando graba la extensión de VS Code): el instalador no debe matarlo, porque
# cortar una grabación deja los voltajes encendidos. Se detiene (código 5) y la instalación anterior sigue entera.
# La ventana no se puede abrir en el runner (sin OpenGL); se ocupa el .exe con una prueba simulada larga.
$app = Start-Process "$dir/PicBrnCraft.exe" -ArgumentList 'cli', 'vtest', '--sim', '--chip', '16F887', '--seconds', '120' -PassThru
Start-Sleep 3
if ($app.HasExited) { throw 'La prueba simulada no siguió en marcha' }
$argumentos = $opciones + '/CURRENTUSER' + "/DIR=$dir" + '/TASKS=path'
$p = Start-Process $setup.FullName -ArgumentList $argumentos -Wait -PassThru
$siguio = -not $app.HasExited
if ($siguio) { $app.Kill(); $app.WaitForExit() }
Write-Host "Actualizar con el programa en uso: código $($p.ExitCode), el programa siguió en marcha: $siguio"
if ($p.ExitCode -eq 0 -or -not $siguio) { throw 'El instalador debía detenerse sin cerrar el programa en uso' }
if (-not ((& "$dir/PicBrnCraft.exe" cli chips --json | Out-String) | ConvertFrom-Json).ok) { throw 'La instalación anterior quedó dañada' }
# Ya cerrado, la actualización debe terminar bien.
$p = Start-Process $setup.FullName -ArgumentList $argumentos -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Actualizar después de cerrar terminó con código $($p.ExitCode)" }

# Instalación limpia: quita la anterior y conserva los datos; «cero» además los mueve a un respaldo.
$datos = Join-Path $env:APPDATA 'PicBrnCraft'
New-Item -ItemType Directory -Force $datos | Out-Null
Set-Content "$datos/marca.txt" 'mis ajustes'
foreach ($modo in 'limpia', 'cero') {
    $p = Start-Process $setup.FullName -ArgumentList ($argumentos + "/MODO=$modo") -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "La instalación $modo terminó con código $($p.ExitCode)" }
    if (-not (Test-Path "$dir/PicBrnCraft.exe")) { throw "La instalación $modo no dejó el programa" }
    if (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -notcontains $dir) { throw "La instalación $modo no quedó en el PATH" }
    if ($modo -eq 'limpia' -and -not (Test-Path "$datos/marca.txt")) { throw 'La instalación limpia perdió los datos' }
}
if (Test-Path "$datos/marca.txt") { throw 'Empezar de cero no movió los datos' }
if (-not (Get-ChildItem "$datos.respaldo-*/marca.txt")) { throw 'Empezar de cero no dejó respaldo' }

$p = Start-Process "$dir/unins000.exe" -ArgumentList $opciones -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "El desinstalador terminó con código $($p.ExitCode)" }
# unins000 se relanza desde %TEMP% y puede tardar un momento en terminar.
for ($i = 0; $i -lt 30 -and (Test-Path "$dir/PicBrnCraft.exe"); $i++) { Start-Sleep 1 }
if (Test-Path "$dir/PicBrnCraft.exe") { throw 'No se desinstaló' }
Start-Sleep 2
if (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -contains $dir) { throw 'Sigue en el PATH' }
# Para todos los usuarios (el runner es administrador): PATH del equipo. Se instala dos veces, como al actualizar.
$todos = Join-Path $env:ProgramFiles 'PicBrnCraft-prueba'
foreach ($vuelta in 1, 2) {
    $p = Start-Process $setup.FullName -ArgumentList ($opciones + '/ALLUSERS' + "/DIR=`"$todos`"" + '/TASKS=path') -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "El instalador para todos los usuarios terminó con código $($p.ExitCode) (vuelta $vuelta)" }
}
$entradas = @([Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';' | Where-Object { $_ -eq $todos })
if ($entradas.Count -ne 1) { throw "El PATH del equipo tiene $($entradas.Count) entradas de la app (debe tener 1)" }
if (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -contains $todos) { throw 'La instalación para todos tocó el PATH del usuario' }

$p = Start-Process "$todos/unins000.exe" -ArgumentList $opciones -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "El desinstalador terminó con código $($p.ExitCode)" }
for ($i = 0; $i -lt 30 -and (Test-Path "$todos/PicBrnCraft.exe"); $i++) { Start-Sleep 1 }
if (Test-Path "$todos/PicBrnCraft.exe") { throw 'No se desinstaló (todos los usuarios)' }
Start-Sleep 2
if (([Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';') -contains $todos) { throw 'Sigue en el PATH del equipo' }
Write-Host 'Instalador correcto (usuario y todos los usuarios)'

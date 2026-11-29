# Empaqueta una compilación release ya hecha: instalador, .zip, .vsix y SHA256SUMS.txt en dist/.
#   cd app; cargo build --release; ./installer/package.ps1
# Requiere PowerShell 7, Node.js (npx) e Inno Setup 6.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$app = Split-Path $PSScriptRoot -Parent
$raiz = Split-Path $app -Parent
$dist = Join-Path $raiz 'dist'
$exe = Join-Path $app 'target/release/PicBrnCraft.exe'
if (-not (Test-Path $exe)) { throw "Falta $exe. Ejecute antes: cargo build --release" }

$version = (Select-String -Path "$app/Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
$extension = Get-Content "$app/vscode-extension/package.json" -Raw | ConvertFrom-Json
if ($extension.version -ne $version) { throw "La extensión es $($extension.version) y Cargo.toml es $version" }

$iscc = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'No se encontró Inno Setup 6 (ISCC.exe)' }

if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory $dist | Out-Null

# La extensión lleva el programa dentro (bin/); vsce solo incluye la licencia si está en su carpeta.
Copy-Item "$raiz/LICENSE" "$app/vscode-extension/LICENSE"
New-Item -ItemType Directory -Force "$app/vscode-extension/bin" | Out-Null
Copy-Item $exe "$app/vscode-extension/bin/"
Push-Location "$app/vscode-extension"
try { npx --yes '@vscode/vsce' package --target win32-x64 --allow-missing-repository -o "$dist/picbrncraft-$version.vsix" }
finally {
    Pop-Location
    Remove-Item "$app/vscode-extension/LICENSE"
    Remove-Item "$app/vscode-extension/bin" -Recurse
}

Compress-Archive -Path $exe, "$raiz/README.md", "$raiz/LICENSE" -DestinationPath "$dist/PicBrnCraft-$version-windows.zip"

& $iscc /Qp "/DVersion=$version" "/DSalida=$dist" "$PSScriptRoot/PicBrnCraft.iss"

Get-ChildItem $dist -File | Get-FileHash -Algorithm SHA256 |
    ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" } |
    Set-Content "$dist/SHA256SUMS.txt"
Get-ChildItem $dist | Format-Table Name, Length
if ($env:GITHUB_OUTPUT) { "version=$version" >> $env:GITHUB_OUTPUT }

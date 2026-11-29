; Instalador de PicBrnCraft (Inno Setup 6). Lo compila installer/package.ps1,
; que pasa la versión con /DVersion=x.y.z y la carpeta de salida con /DSalida=...
#ifndef Version
  #error Falta /DVersion=x.y.z
#endif
#ifndef Salida
  #define Salida "..\..\dist"
#endif

[Setup]
AppId={{7C1F4B2E-9A3D-4E86-B5C0-2D8F61A4E937}
AppName=PicBrnCraft
AppVersion={#Version}
AppPublisher=PicBrnCraft
AppPublisherURL=https://github.com/yetto-tools/PicBrnCraft
AppSupportURL=https://github.com/yetto-tools/PicBrnCraft/issues
DefaultDirName={autopf}\PicBrnCraft
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
; Por defecto se instala solo para el usuario actual, sin pedir administrador.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\PicBrnCraft.exe
ChangesEnvironment=yes
OutputDir={#Salida}
OutputBaseFilename=PicBrnCraft-{#Version}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
es.AddToPath=Añadir PicBrnCraft al PATH (lo usa la extensión de VS Code)
en.AddToPath=Add PicBrnCraft to PATH (used by the VS Code extension)

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "path"; Description: "{cm:AddToPath}"

[Files]
Source: "..\target\release\PicBrnCraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PicBrnCraft"; Filename: "{app}\PicBrnCraft.exe"
Name: "{autodesktop}\PicBrnCraft"; Filename: "{app}\PicBrnCraft.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PicBrnCraft.exe"; Description: "{cm:LaunchProgram,PicBrnCraft}"; Flags: nowait postinstall skipifsilent

[Code]
// PATH del usuario o del equipo, según el tipo de instalación.
function EnvRoot: Integer;
begin
  if IsAdminInstallMode then Result := HKEY_LOCAL_MACHINE else Result := HKEY_CURRENT_USER;
end;

function EnvKey: String;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

// Quita la carpeta de la app del PATH y, si Add es verdadero, la vuelve a poner al final.
procedure SetPath(Add: Boolean);
var
  Old, New, Dir: String;
  P: Integer;
begin
  Dir := ExpandConstant('{app}');
  if not RegQueryStringValue(EnvRoot, EnvKey, 'Path', Old) then Old := '';
  New := ';' + Old + ';';
  P := Pos(';' + Uppercase(Dir) + ';', Uppercase(New));
  // Sin cambios que hacer: no reescribir el PATH.
  if (P = 0) and not Add then exit;
  if (P > 0) and Add then exit;
  if P > 0 then Delete(New, P, Length(Dir) + 1);
  New := Copy(New, 2, Length(New) - 2);
  if Add then
  begin
    if (New <> '') and (New[Length(New)] <> ';') then New := New + ';';
    New := New + Dir;
  end;
  RegWriteExpandStringValue(EnvRoot, EnvKey, 'Path', New);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('path') then SetPath(True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then SetPath(False);
end;

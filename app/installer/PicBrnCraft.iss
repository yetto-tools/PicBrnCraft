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
es.PreviousTitle=Ya hay una instalación de PicBrnCraft
en.PreviousTitle=PicBrnCraft is already installed
es.PreviousSubtitle=Elija cómo continuar
en.PreviousSubtitle=Choose how to continue
es.PreviousFound=Se encontró:
en.PreviousFound=Found:
es.PreviousNew=Va a instalar la versión
en.PreviousNew=You are about to install version
es.ForAll=para todos los usuarios
en.ForAll=for all users
es.ForMe=solo para este usuario
en.ForMe=for this user only
es.ModeUpdate=Actualizar y conservar lo existente (recomendado)
en.ModeUpdate=Update and keep what is there (recommended)
es.ModeClean=Instalación limpia: quitar las versiones anteriores y conservar mis ajustes y chips
en.ModeClean=Clean install: remove previous versions and keep my settings and chips
es.ModeReset=Empezar de cero: quitar las versiones anteriores y guardar mis ajustes y chips en un respaldo
en.ModeReset=Start over: remove previous versions and move my settings and chips to a backup
es.CloseApp=Cierre PicBrnCraft (y espere a que termine cualquier grabación) y vuelva a intentarlo.
en.CloseApp=Close PicBrnCraft (and wait for any programming to finish) and try again.
es.RemoveFailed=No se pudo desinstalar la versión anterior. Desinstálela desde «Aplicaciones» de Windows y vuelva a intentarlo.
en.RemoveFailed=The previous version could not be uninstalled. Remove it from Windows "Apps" and try again.
es.BackupFailed=No se pudieron respaldar todos sus ajustes. No se instaló nada; revise la carpeta:
en.BackupFailed=Your settings could not be fully backed up. Nothing was installed; check the folder:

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
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1F4B2E-9A3D-4E86-B5C0-2D8F61A4E937}_is1';
  ModeUpdate = 0;
  ModeClean = 1;
  ModeReset = 2;

var
  PreviousPage: TInputOptionWizardPage;

// «PicBrnCraft 0.4.2 (para todos los usuarios) en C:\...», o nada si no está instalado ahí.
function Previous(Root: Integer; Scope: String): String;
var
  Version, Dir: String;
begin
  Result := '';
  if not RegKeyExists(Root, UninstallKey) then exit;
  if not RegQueryStringValue(Root, UninstallKey, 'DisplayVersion', Version) then Version := '?';
  if not RegQueryStringValue(Root, UninstallKey, 'InstallLocation', Dir) then Dir := '?';
  Result := '  • PicBrnCraft ' + Version + ' (' + Scope + ') — ' + Dir + #13#10;
end;

function AnyPrevious: Boolean;
begin
  Result := RegKeyExists(HKLM, UninstallKey) or RegKeyExists(HKCU, UninstallKey);
end;

procedure InitializeWizard;
begin
  PreviousPage := CreateInputOptionPage(wpLicense, CustomMessage('PreviousTitle'), CustomMessage('PreviousSubtitle'),
    CustomMessage('PreviousFound') + #13#10 + Previous(HKLM, CustomMessage('ForAll')) + Previous(HKCU, CustomMessage('ForMe')) +
    CustomMessage('PreviousNew') + ' {#Version}.', True, False);
  PreviousPage.Add(CustomMessage('ModeUpdate'));
  PreviousPage.Add(CustomMessage('ModeClean'));
  PreviousPage.Add(CustomMessage('ModeReset'));
  PreviousPage.SelectedValueIndex := ModeUpdate;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = PreviousPage.ID) and not AnyPrevious;
end;

// En silencio: /MODO=limpia o /MODO=cero; sin él, actualizar.
function Mode: Integer;
begin
  if not WizardSilent then Result := PreviousPage.SelectedValueIndex
  else if CompareText(ExpandConstant('{param:MODO|}'), 'limpia') = 0 then Result := ModeClean
  else if CompareText(ExpandConstant('{param:MODO|}'), 'cero') = 0 then Result := ModeReset
  else Result := ModeUpdate;
end;

function AppRunning: Boolean;
var
  Locator, Service, List: Variant;
begin
  Result := False;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    List := Service.ExecQuery('SELECT ProcessId FROM Win32_Process WHERE Name = ''PicBrnCraft.exe''');
    Result := List.Count > 0;
  except
  end;
end;

// Ejecuta el desinstalador de la copia registrada en Root. Devuelve el error, o nada si quedó quitada.
function RemovePrevious(Root: Integer): String;
var
  Command: String;
  Code, I: Integer;
  Started: Boolean;
begin
  Result := '';
  if not RegQueryStringValue(Root, UninstallKey, 'UninstallString', Command) then exit;
  Command := RemoveQuotes(Command);
  // La copia de todos los usuarios pide permiso de administrador para quitarse.
  if (Root = HKLM) and not IsAdminInstallMode then
    Started := ShellExec('runas', Command, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code)
  else
    Started := Exec(Command, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code);
  // El desinstalador se relanza desde la carpeta temporal y puede seguir después de borrar su registro (todavía ha de
  // quitar el PATH): no instalar hasta que se borre a sí mismo, que es lo último que hace.
  I := 0;
  while Started and (RegKeyExists(Root, UninstallKey) or FileExists(Command)) and (I < 60) do
  begin
    Sleep(500);
    I := I + 1;
  end;
  if RegKeyExists(Root, UninstallKey) then Result := CustomMessage('RemoveFailed');
end;

// Mueve el contenido de una carpeta de datos a «<carpeta>.respaldo-fecha»; no borra nada.
// «actualizaciones» se queda: desde ahí se puede estar ejecutando este mismo instalador.
function Backup(Dir: String): String;
var
  Dest: String;
  Find: TFindRec;
begin
  Result := '';
  if not DirExists(Dir) then exit;
  Dest := Dir + '.respaldo-' + GetDateTimeString('yyyymmdd-hhnnss', #0, #0);
  if not ForceDirectories(Dest) then
  begin
    Result := CustomMessage('BackupFailed') + ' ' + Dir;
    exit;
  end;
  if FindFirst(Dir + '\*', Find) then
  try
    repeat
      if (Find.Name <> '.') and (Find.Name <> '..') and (CompareText(Find.Name, 'actualizaciones') <> 0) then
        if not RenameFile(Dir + '\' + Find.Name, Dest + '\' + Find.Name) then
          Result := CustomMessage('BackupFailed') + ' ' + Dest;
    until not FindNext(Find);
  finally
    FindClose(Find);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Other: Integer;
  Duplicate: Boolean;
begin
  Result := '';
  if IsAdminInstallMode then Other := HKCU else Other := HKLM;
  // Al actualizar, una copia del otro tipo quedaría duplicada: también se quita (no en silencio, pediría permiso).
  Duplicate := (Mode = ModeUpdate) and not WizardSilent and RegKeyExists(Other, UninstallKey);
  if (Mode = ModeUpdate) and not Duplicate then exit;
  if AppRunning then
  begin
    Result := CustomMessage('CloseApp');
    exit;
  end;
  if Duplicate then
  begin
    Result := RemovePrevious(Other);
    exit;
  end;
  Result := RemovePrevious(HKLM);
  if Result = '' then Result := RemovePrevious(HKCU);
  if (Result <> '') or (Mode <> ModeReset) then exit;
  // Las de los nombres anteriores también: si no, la app volvería a traer de ellas los ajustes al abrirse.
  Result := Backup(ExpandConstant('{userappdata}\PicBrnCraft'));
  if Result = '' then Result := Backup(ExpandConstant('{userappdata}\Forja'));
  if Result = '' then Result := Backup(ExpandConstant('{userappdata}\k150-studio'));
end;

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

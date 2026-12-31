; Installateur de Prisme, pour l'utilisateur courant : aucun droit administrateur.
; Compiler : cargo build --release --bins, puis ISCC installer\prisme.iss
#define Exe "..\target\release\prisme.exe"
#define Version GetVersionNumbersString(Exe)
#define Short Copy(Version, 1, RPos(".", Version) - 1)

[Setup]
AppId={{6E0B4B55-6E0C-4B0E-9A53-0C5B7D0F6A21}
AppName=Prisme
AppVersion={#Short}
AppPublisher=Prisme
DefaultDirName={localappdata}\Programs\Prisme
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\target\installer
OutputBaseFilename=Prisme-{#Short}-installateur
SetupIconFile=..\assets\prisme.ico
UninstallDisplayIcon={app}\prisme.exe
UninstallDisplayName=Prisme
LicenseFile=..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
fr.Autostart=Lancer Prisme au démarrage de Windows
en.Autostart=Start Prisme with Windows
es.Autostart=Iniciar Prisme con Windows
de.Autostart=Prisme mit Windows starten
pt.Autostart=Iniciar o Prisme com o Windows
fr.Launch=Ouvrir Prisme
en.Launch=Open Prisme
es.Launch=Abrir Prisme
de.Launch=Prisme öffnen
pt.Launch=Abrir o Prisme
fr.KeepConfig=Supprimer aussi tes profils et réglages ?
en.KeepConfig=Also delete your profiles and settings?
es.KeepConfig=¿Eliminar también tus perfiles y ajustes?
de.KeepConfig=Auch deine Profile und Einstellungen löschen?
pt.KeepConfig=Excluir também seus perfis e ajustes?

[Tasks]
Name: "autostart"; Description: "{cm:Autostart}"; Flags: unchecked

[Files]
Source: "..\target\release\prisme.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\prisme-ui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\prisme-ecrans.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\prisme-probe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENCES-TIERCES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Prisme"; Filename: "{app}\prisme.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Prisme"; ValueData: """{app}\prisme.exe"" --tray"; Tasks: autostart
; l'option peut aussi avoir été activée depuis Prisme : la retirer dans tous les cas
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Prisme"; Flags: uninsdeletevalue

[UninstallDelete]
; copie d'OpenRGB installée par Prisme
Type: filesandordirs; Name: "{localappdata}\Prisme\openrgb"

[Run]
Filename: "{app}\prisme.exe"; Description: "{cm:Launch}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\prisme.exe"; Parameters: "--tray"; Flags: nowait; Check: WizardSilent and not Reopen
; mise à jour demandée depuis la fenêtre de Prisme : la rouvrir
Filename: "{app}\prisme.exe"; Flags: nowait; Check: WizardSilent and Reopen

[Code]
function Reopen(): Boolean;
begin
  Result := ExpandConstant('{param:ouvrir|0}') = '1';
end;

{ La classe évite de fermer un dossier « Prisme » ouvert dans l'Explorateur, qui porte le même titre. }
function FindWindowW(ClassName, Title: String): HWND;
  external 'FindWindowW@user32.dll stdcall';

function Running(): Boolean;
begin
  Result := (FindWindowByClassName('PrismeEngine') <> 0) or CheckForMutexes('Local\PrismeEngine,Local\PrismeUi,Local\PrismeEcrans');
end;

{ Ferme l'interface et le moteur proprement : la configuration est enregistrée et les LED rendues. }
procedure StopPrisme();
var
  Code, I: Integer;
  Wnd: HWND;
begin
  if not Running() then
    Exit;
  Wnd := FindWindowW('Window Class', 'Prisme');
  if Wnd <> 0 then
    PostMessage(Wnd, 16, 0, 0);
  if FileExists(ExpandConstant('{app}\prisme.exe')) then
    Exec(ExpandConstant('{app}\prisme.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 80 do
  begin
    if not Running() then
      Break;
    Sleep(100);
  end;
  Sleep(400);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopPrisme();
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    StopPrisme();
  if (Step = usPostUninstall) and (not UninstallSilent()) then
    if MsgBox(ExpandConstant('{cm:KeepConfig}'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\Prisme'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Prisme'), True, True, True);
    end;
end;

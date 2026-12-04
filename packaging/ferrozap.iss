; Instalador do ferrozap (Inno Setup 6.3 ou mais novo).
;
; Normalmente é compilado pelo packaging\build.ps1, que passa a versão e o
; caminho do executável:
;   ISCC.exe /DAppVersion=0.1.0 /DExePath=C:\...\ferrozap.exe /DOutputDir=C:\...\dist packaging\ferrozap.iss
;
; Instala por usuário (sem UAC) em %LOCALAPPDATA%\Programs\ferrozap; quem
; quiser instalar para todos pode escolher na primeira tela (pede elevação).
; O executável não é assinado: o SmartScreen avisa na primeira execução.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef ExePath
  #define ExePath "..\target\release\ferrozap.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
; Precisa ser igual a ferrozap_desktop::app_user_model_id("EmberZap") (toast.rs), o ID
; usado pelos toasts: assim atalho, botão da barra de tarefas e notificações
; ficam agrupados como um app só.
#ifndef AppUserModelID
  #define AppUserModelID "EmberZap.Desktop"
#endif
#define ProtocolName "URL:EmberZap"

[Setup]
AppId={{695528AE-4548-44A1-8FDD-1D62C3B47433}
AppName=EmberZap
AppVersion={#AppVersion}
AppVerName=EmberZap {#AppVersion}
AppPublisher=Jose Hiago Araujo da Costa
AppComments=Cliente WhatsApp não oficial para desktop
VersionInfoVersion={#AppVersion}
VersionInfoProductName=EmberZap
VersionInfoDescription=Instalador do EmberZap
DefaultDirName={autopf}\ferrozap
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#OutputDir}
OutputBaseFilename=ferrozap-{#AppVersion}-x64-setup
SetupIconFile=..\crates\app\assets\ferrozap.ico
UninstallDisplayIcon={app}\ferrozap.exe
UninstallDisplayName=EmberZap
LicenseFile=..\LICENSE
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
brazilianportuguese.ProtocolTask=Abrir links whatsapp://send?phone=... com o EmberZap (tira esses links do app oficial)
english.ProtocolTask=Open whatsapp://send?phone=... links with EmberZap (takes them away from the official app)
brazilianportuguese.ProtocolGroup=Integração:
english.ProtocolGroup=Integration:
brazilianportuguese.DeleteData=Apagar também as conversas, as mídias e a sessão do WhatsApp guardadas em
english.DeleteData=Also delete the chats, media and WhatsApp session stored in
brazilianportuguese.DeleteDataHint=Escolha "Não" para mantê-las caso reinstale o EmberZap.
english.DeleteDataHint=Choose "No" to keep them in case you reinstall EmberZap.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
; Desligado por padrão: registrar o protocolo sequestra os links "Conversar no
; WhatsApp" de sites, que hoje abrem o app oficial.
Name: "protocol"; Description: "{cm:ProtocolTask}"; GroupDescription: "{cm:ProtocolGroup}"; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "ferrozap.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\EmberZap"; Filename: "{app}\ferrozap.exe"; WorkingDir: "{app}"; Comment: "Cliente WhatsApp não oficial"; AppUserModelID: "{#AppUserModelID}"
Name: "{autodesktop}\EmberZap"; Filename: "{app}\ferrozap.exe"; WorkingDir: "{app}"; AppUserModelID: "{#AppUserModelID}"; Tasks: desktopicon

[Registry]
; whatsapp:// -> ferrozap.exe "whatsapp://send?phone=5511..." (só com a tarefa "protocol").
; HKA = HKCU numa instalação por usuário, HKLM numa instalação para todos.
; A chave "whatsapp" pode já existir (app oficial, navegador): os valores da raiz
; só são criados se faltarem, e nada aqui tem uninsdelete* — a desinstalação
; (RemoveProtocolIfOurs, abaixo) só apaga o que ainda aponta para o ferrozap.
Root: HKA; Subkey: "Software\Classes\whatsapp"; ValueType: string; ValueName: ""; ValueData: "{#ProtocolName}"; Flags: createvalueifdoesntexist; Tasks: protocol
Root: HKA; Subkey: "Software\Classes\whatsapp"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: createvalueifdoesntexist; Tasks: protocol
Root: HKA; Subkey: "Software\Classes\whatsapp\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\ferrozap.exe"",0"; Tasks: protocol
Root: HKA; Subkey: "Software\Classes\whatsapp\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ferrozap.exe"" ""%1"""; Tasks: protocol

[Run]
Filename: "{app}\ferrozap.exe"; Description: "{cm:LaunchProgram,EmberZap}"; Flags: nowait postinstall skipifsilent

[Code]
function PointsToUs(RootKey: Integer; SubKey: String): Boolean;
var
  Value: String;
begin
  Result := RegQueryStringValue(RootKey, SubKey, '', Value) and
            (Pos(Lowercase(ExpandConstant('{app}\ferrozap.exe')), Lowercase(Value)) > 0);
end;

{ Desfaz a tarefa "protocol" sem tocar no que outro app tenha registrado. }
procedure RemoveProtocolIfOurs();
var
  RootKey: Integer;
  Value: String;
  SubKeys: TArrayOfString;
begin
  if IsAdminInstallMode then
    RootKey := HKLM
  else
    RootKey := HKCU;

  if PointsToUs(RootKey, 'Software\Classes\whatsapp\shell\open\command') then
  begin
    RegDeleteKeyIncludingSubkeys(RootKey, 'Software\Classes\whatsapp\shell\open');
    RegDeleteKeyIfEmpty(RootKey, 'Software\Classes\whatsapp\shell');
  end;
  if PointsToUs(RootKey, 'Software\Classes\whatsapp\DefaultIcon') then
    RegDeleteKeyIncludingSubkeys(RootKey, 'Software\Classes\whatsapp\DefaultIcon');

  { Se a chave raiz foi criada pelo instalador e ficou vazia, sai também. }
  if RegQueryStringValue(RootKey, 'Software\Classes\whatsapp', '', Value) and
     (Value = '{#ProtocolName}') and
     RegGetSubkeyNames(RootKey, 'Software\Classes\whatsapp', SubKeys) and
     (GetArrayLength(SubKeys) = 0) then
    RegDeleteKeyIncludingSubkeys(RootKey, 'Software\Classes\whatsapp');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep <> usPostUninstall then
    exit;

  RemoveProtocolIfOurs();

  { O próprio app registra o AUMID dos toasts em HKCU na primeira execução. }
  RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\AppUserModelId\{#AppUserModelID}');
  RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\AppUserModelId\ferrozap.Desktop');

  { Os dados do usuário só saem se ele pedir; numa desinstalação silenciosa ficam. }
  DataDir := ExpandConstant('{localappdata}\ferrozap');
  if DirExists(DataDir) and (not UninstallSilent) then
    if MsgBox(CustomMessage('DeleteData') + #13#10 + DataDir + '?' + #13#10#13#10 + CustomMessage('DeleteDataHint'),
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(DataDir, True, True, True);
end;

#define AppName "Veyra Browser"
#define AppExeName "Veyra.exe"
#define AppPublisher "Lorkken"
#define AppVersion "0.1.5"
#define DisplayVersion "v." + AppVersion + "-stable"
#define ReleaseName "Veyra-" + DisplayVersion
#define FileVersion "0.1.5.0"

[Setup]
; Keep this ID stable for all per-user upgrades.
AppId={{d879ef42-c8b9-4744-9981-67ccd67f924d}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#DisplayVersion}
AppPublisher={#AppPublisher}
AppCopyright=Copyright © 2026 {#AppPublisher}
VersionInfoVersion={#FileVersion}
VersionInfoTextVersion={#FileVersion}
VersionInfoProductVersion={#FileVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Setup
VersionInfoOriginalFileName=Veyra_Setup.exe
MinVersion=10.0
#if Ver >= EncodeVer(7, 0, 0)
SetupArchitecture=x64
#endif
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableDirPage=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
UsePreviousAppDir=yes
UsePreviousGroup=yes
UsePreviousTasks=yes
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName} {#DisplayVersion}
Uninstallable=yes
WizardStyle=modern
SetupIconFile=..\assets\icons\veyra.ico
#if Ver >= EncodeVer(6, 6, 0)
WizardImageFile=..\assets\icons\veyra-128.png
WizardSmallImageFile=..\assets\icons\veyra-48.png
WizardImageStretch=no
#endif
OutputDir=..\dist
OutputBaseFilename={#ReleaseName}-Setup
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
english.RuntimeRequired=Veyra requires Microsoft WebView2 Evergreen Runtime. Open Microsoft's official page to install it? Run Setup again afterwards.
russian.RuntimeRequired=Для Veyra нужен Microsoft WebView2 Evergreen Runtime. Открыть официальный сайт Microsoft для установки компонента? Затем повторно запустите установщик Veyra.
english.OpenFailed=Unable to open the official Microsoft WebView2 download page.
russian.OpenFailed=Не удалось открыть официальную страницу загрузки Microsoft WebView2.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\{#ReleaseName}.exe"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion
Source: "..\dist\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\RUST-LIBRARY.html"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\SECURITY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\BUILD.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\PERFORMANCE.md"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
Root: HKCU; Subkey: "Software\Classes\VeyraHTML"; ValueType: string; ValueData: "Veyra Browser"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VeyraHTML\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExeName}"" ""%1"""
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Veyra web browser"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "Software\VeyraBrowser\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "VeyraHTML"
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "VeyraHTML"
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "VeyraHTML"
Root: HKCU; Subkey: "Software\VeyraBrowser\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "VeyraHTML"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent

[Code]
function HasRuntime(Root: Integer): Boolean;
var
  Version: String;
  PackedVersion: Int64;
begin
  Result := RegQueryStringValue(Root,
    'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version)
    and StrToVersion(Version, PackedVersion) and (PackedVersion > 0);
end;

function InitializeSetup(): Boolean;
var
  Code: Integer;
begin
  Result := HasRuntime(HKLM32) or HasRuntime(HKCU);
  if Result then Exit;
  Log('Microsoft WebView2 Evergreen Runtime is missing.');
  if WizardSilent then Exit;
  if MsgBox(CustomMessage('RuntimeRequired'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    if not ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/#download-section',
        '', '', SW_SHOWNORMAL, ewNoWait, Code) then
      MsgBox(CustomMessage('OpenFailed'), mbError, MB_OK);
end;

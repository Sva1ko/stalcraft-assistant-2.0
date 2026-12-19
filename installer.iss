#define MyAppName "STALCRAFT Assistant RU — Reborn"
#define MyAppVersion "2.0.0"
#define MyAppPublisher "STALCRAFT Assistant RU"
#define MyAppExeName "stalcraft-assistant-ru.exe"
[Setup]
AppId={{B1E4F0C2-2D13-4D39-9D6B-5A12C0FFEE01}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\STALCRAFT Assistant RU
DefaultGroupName=STALCRAFT Assistant RU
OutputDir=dist
OutputBaseFilename=STALCRAFT-Assistant-RU-Setup
SetupIconFile=assets\stalcraft.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
ArchitecturesInstallIn64BitMode=x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
[Files]
Source: "target\release\stalcraft-assistant-ru.exe"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{group}\STALCRAFT Assistant RU"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\STALCRAFT Assistant RU"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Запустить STALCRAFT Assistant RU"; Flags: postinstall nowait skipifsilent

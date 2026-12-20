#define MyAppName "STALZONE HELPER"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "STALZONE HELPER"

[Setup]
AppId={{A3D12D45-9E9B-4A2C-9C12-7D55B80F2A31}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\STALZONE HELPER
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=STALZONE-HELPER-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64
UninstallDisplayIcon={app}\stalzone-helper.exe
SetupIconFile=

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\stalzone-helper.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\STALZONE HELPER"; Filename: "{app}\stalzone-helper.exe"
Name: "{autodesktop}\STALZONE HELPER"; Filename: "{app}\stalzone-helper.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\stalzone-helper.exe"; Description: "Запустить STALZONE HELPER"; Flags: postinstall nowait skipifsilent

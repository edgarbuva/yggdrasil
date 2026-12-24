; Instala para el usuario actual, sin pedir permisos de administrador.
; Lo llama package.ps1, que define Version y Numbers.
[Setup]
AppId={{20D8B7C5-6E35-4B8F-9A0B-6C1F6B5E8A41}
AppName=Drasil
AppVersion={#Version}
AppPublisher=Drasil
AppPublisherURL=https://github.com/edgarbuva/yggdrasil
VersionInfoVersion={#Numbers}
DefaultDirName={autopf}\Yggdrasil
DefaultGroupName=Drasil
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\..\assets\brand\icon.ico
UninstallDisplayIcon={app}\yggdrasil.exe
OutputDir=..\..\dist
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\yggdrasil.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Drasil"; Filename: "{app}\yggdrasil.exe"
Name: "{autodesktop}\Drasil"; Filename: "{app}\yggdrasil.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\yggdrasil.exe"; Description: "{cm:LaunchProgram,Drasil}"; Flags: nowait postinstall skipifsilent

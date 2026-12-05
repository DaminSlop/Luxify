; Inno Setup script for the Luxify installer. Built by windows/build-windows.sh.
#ifndef SourceDir
  #define SourceDir "..\dist\windows\Luxify"
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif

[Setup]
AppId={{6D1B5A0E-4C0B-4F5B-9A7E-1C1F2E3A7B10}
AppName=Luxify
AppVersion=1.0.0
AppPublisher=Luxify
DefaultDirName={autopf}\Luxify
DefaultGroupName=Luxify
OutputDir={#OutDir}
OutputBaseFilename=Luxify-Setup
Compression=lzma2
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\bin\luxify.exe
WizardStyle=modern

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{group}\Luxify"; Filename: "{app}\bin\luxify.exe"
Name: "{autodesktop}\Luxify"; Filename: "{app}\bin\luxify.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\bin\luxify.exe"; Description: "Start Luxify"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

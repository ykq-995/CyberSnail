#ifndef AppVersion
#error AppVersion is required
#endif
[Setup]
AppId={{6A57D90B-518F-4669-B40A-5C4EB32288B3}
AppName=CyberSnail
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
AppPublisher=CyberSnail
AppPublisherURL=https://github.com/ykq-995/CyberSnail
DefaultDirName={localappdata}\Programs\CyberSnail
PrivilegesRequired=lowest
ArchitecturesAllowed=x64
DisableProgramGroupPage=yes
DisableWelcomePage=no
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
SetupIconFile=..\assets\Pet.ico
UninstallDisplayIcon={app}\Pet.ico
OutputDir=..\dist
OutputBaseFilename=CyberSnail-{#AppVersion}-windows-x64-setup
[Files]
Source: "..\target\release\cybersnail.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\Pet.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "update.ps1"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\赛博小蜗"; Filename: "{app}\cybersnail.exe"; IconFilename: "{app}\Pet.ico"
[Run]
Filename: "{app}\cybersnail.exe"; Description: "启动赛博小蜗"; Flags: postinstall nowait skipifsilent

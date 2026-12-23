; Inno Setup: iscc /DVersion=0.13.0 installer.iss
; The folder differs from the one of the Electron version, so neither overwrites the files of the other
[Setup]
AppId={{6D0B6C0A-5B0E-4C53-9C43-0E9B4C1F7A52}
AppName=Icetify
AppVersion={#Version}
AppPublisher=cloxyowo
AppPublisherURL=https://github.com/cloxyowo/icetify
DefaultDirName={localappdata}\Programs\Icetify Native
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
AppMutex=IcetifyIsRunning
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\icetify.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=dist
OutputBaseFilename=Icetify-{#Version}-Setup

[Files]
Source: "ship\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Icetify"; Filename: "{app}\icetify.exe"

[Run]
Filename: "{app}\icetify.exe"; Description: "Start Icetify"; Flags: nowait postinstall skipifsilent

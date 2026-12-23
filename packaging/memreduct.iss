#ifndef AppVersion
  #error AppVersion required
#endif
[Setup]
AppId={{1A6F363B-F2D2-4F39-B2A5-353493AF8091}
AppName=Mem Reduct Rust
AppVersion={#AppVersion}
AppPublisher=hikiasi
AppPublisherURL=https://github.com/hikiasi/memreduct-rust
AppUpdatesURL=https://github.com/hikiasi/memreduct-rust/releases
DefaultDirName={localappdata}\Programs\Mem Reduct Rust
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=memreduct-{#AppVersion}-setup
SetupIconFile=..\src\res\memreduct.ico
UninstallDisplayIcon={app}\memreduct.exe
VersionInfoVersion={#AppVersion}.0
VersionInfoDescription=Mem Reduct Rust Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Files]
Source: "..\target\distribution\memreduct.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Mem Reduct Rust"; Filename: "{app}\memreduct.exe"

[Run]
Filename: "{app}\memreduct.exe"; Description: "{cm:LaunchProgram,Mem Reduct Rust}"; Flags: nowait postinstall skipifsilent unchecked


#ifndef PreviewNumber
  #define PreviewNumber "2"
#endif

[Setup]
AppId={{D8250ED6-6AF7-4BCC-9622-933AC4E2C86F}
AppName=Sen Browser
AppVersion=0.1.0 Preview {#PreviewNumber}
VersionInfoVersion=0.1.0.{#PreviewNumber}
AppPublisher=Sen Browser
AppPublisherURL=https://sen-browser.vercel.app
DefaultDirName={localappdata}\Programs\Sen Browser
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\sen.ico
UninstallDisplayIcon={app}\sen-browser.exe
OutputDir=..\dist\release
OutputBaseFilename=SenBrowser-Setup-Windows-x64
WizardStyle=modern

[Files]
Source: "..\dist\release\browser\sen-browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\release\browser\Start-Sen.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\release\browser\scripts\*"; DestDir: "{app}\scripts"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Sen Browser"; Filename: "{app}\Start-Sen.cmd"; WorkingDir: "{app}"; IconFilename: "{app}\sen-browser.exe"

[Run]
Filename: "{app}\Start-Sen.cmd"; Description: "Open Sen Browser"; WorkingDir: "{app}"; Flags: postinstall shellexec nowait skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\runtime\webkit"
Type: dirifempty; Name: "{app}\runtime"

#ifndef PreviewNumber
  #define PreviewNumber "3"
#endif
#ifdef SenBundleWebKit
  #define InstallerName "SenBrowser-Setup-Offline-Windows-x64"
#else
  #define InstallerName "SenBrowser-Setup-Windows-x64"
#endif

[Setup]
AppId={{D8250ED6-6AF7-4BCC-9622-933AC4E2C86F}
AppName=Sen Browser
AppVersion=0.1.0 Preview {#PreviewNumber}
VersionInfoVersion=0.1.0.{#PreviewNumber}
VersionInfoProductName=Sen Browser
VersionInfoProductVersion=0.1.0.{#PreviewNumber}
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
OutputBaseFilename={#InstallerName}
WizardStyle=modern
#ifndef SenBundleWebKit
ArchiveExtraction=full
#endif
#ifdef SenSigningCache
SignTool=SenPublisher
SignedUninstaller=yes
SignedUninstallerDir=..\dist\release\{#SenSigningCache}
#endif

[Files]
#ifdef SenBundleWebKit
Source: "..\dist\SenBrowser\runtime\webkit\*"; DestDir: "{app}\runtime\webkit"; Excludes: "INSTALLATION_COMPLETE,DEPENDENCIES_VALIDATED"; Flags: ignoreversion recursesubdirs createallsubdirs
#else
Source: "{#SenWebKitUrl}"; DestDir: "{app}\runtime\webkit"; DestName: "webkit-win64.zip"; ExternalSize: 183384698; Hash: "{#SenWebKitHash}"; Flags: external download extractarchive ignoreversion recursesubdirs createallsubdirs
#endif
Source: "..\dist\release\browser\sen-browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\release\browser\scripts\agent-mcp.mjs"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\dist\release\browser\scripts\setup-ubo.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\dist\release\browser\scripts\ubo\*"; DestDir: "{app}\scripts\ubo"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Sen Browser"; Filename: "{app}\sen-browser.exe"; WorkingDir: "{app}"; IconFilename: "{app}\sen-browser.exe"

[Run]
Filename: "{app}\sen-browser.exe"; Description: "Open Sen Browser"; WorkingDir: "{app}"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\runtime\webkit"
Type: dirifempty; Name: "{app}\runtime"

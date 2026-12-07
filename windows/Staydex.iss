#define ProductName "Staydex"
#ifndef PackageVersion
#define PackageVersion "1.0.1"
#endif
#ifndef PayloadDir
#define PayloadDir "payload"
#endif

[Setup]
AppId=Staydex.Local
AppName={#ProductName}
AppVersion={#PackageVersion}
AppPublisher=Staydex
DefaultDirName={localappdata}\Programs\Staydex
DefaultGroupName=Staydex
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputBaseFilename=Staydex-Setup-Windows-x64
Compression=lzma2
SolidCompression=yes
AppMutex=StaydexLocalServer
DisableProgramGroupPage=yes
UninstallDisplayName=Staydex
WizardStyle=modern

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Staydex"; Filename: "{app}\Staydex.exe"
Name: "{group}\Staydex (restaurant Wi-Fi)"; Filename: "{app}\Staydex.exe"; Parameters: "-Lan"
Name: "{group}\Stop Staydex"; Filename: "{app}\Staydex.exe"; Parameters: "-Stop"

[Run]
Filename: "{app}\Staydex.exe"; Description: "Open Staydex"; Flags: nowait postinstall skipifsilent

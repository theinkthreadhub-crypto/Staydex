#define ProductName "Staydex"
#ifndef PackageVersion
#define PackageVersion "1.0.0"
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
UninstallDisplayName=Staydex
WizardStyle=modern

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Staydex"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File ""{app}\Start-Staydex.ps1"""
Name: "{group}\Staydex (restaurant Wi-Fi)"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File ""{app}\Start-Staydex.ps1"" -Lan"
Name: "{group}\Restaurant setup code"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File ""{app}\Start-Staydex.ps1"" -SetupCode"
Name: "{group}\Stop Staydex"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File ""{app}\Start-Staydex.ps1"" -Stop"

[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden -File ""{app}\Start-Staydex.ps1"""; Description: "Open Staydex"; Flags: nowait postinstall skipifsilent

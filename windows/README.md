# Staydex for Windows x64

This release project builds a native, per-user Inno Setup EXE. The result includes Node, PostgreSQL, the REST and POS apps, Python and Hotel Front Desk. The installer adds Start menu shortcuts and starts the launcher. The target PC uses its normal browser. No Docker, WSL, administrator install or internet download is required on the target PC.

## Build machine

Use Windows x64 with PowerShell 7, Git, Node and pnpm (matching the restaurant repository), and Inno Setup 6. Use the modified Staydex version of the restaurant checkout. The build machine downloads the Windows runtimes and compiles the applications.

```powershell
pwsh -File .\Build-Staydex-Windows.ps1 -RepoRoot C:\source\orderrestro
```

The output is `dist\Staydex-Setup-Windows-x64.exe`. Add `-CertificateThumbprint YOUR_CERTIFICATE_THUMBPRINT` and have Windows SDK SignTool on PATH to sign it using your publisher's certificate. Test the signed installer in a clean Windows 10/11 x64 VM with WAN disconnected before customer release. GitHub Actions builds the installer and runs a clean-install smoke test on Windows.

## User workflow

- Run the installer and leave **Open Staydex** selected on the final screen. It starts the database and opens the Staydex launcher.
- Choose **Set up restaurant** to create the POS owner or **Set up hotel** to create the hotel account. The Windows launcher passes the restaurant setup credential automatically on the local PC.
- **Staydex (restaurant Wi-Fi)** starts the two browser apps on LAN interfaces. Use the PC's stable LAN IP and allow TCP ports 17950 and 17951 on the private network if Windows Firewall blocks them. POS API and PostgreSQL stay on loopback.
- Use **Stop Staydex** before switching between local and LAN start modes or updating. Databases stay under `%LOCALAPPDATA%\Staydex\data`. Uninstalling the executable does not erase them.

The package includes corresponding source and the upstream license. Proprietary redistribution of modified OrderRestro requires a separate commercial arrangement with its upstream rights holder.

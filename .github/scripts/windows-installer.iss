; Windows setup for Storage Clinic, built by .github/workflows/release.yml with Inno Setup 6:
;   ISCC /DAppVersion=0.4.3 /DArch=x64 /DExe=C:\path\storage-clinic.exe /Odist windows-installer.iss
; Offers a desktop shortcut and launching the app when setup finishes. Per-user install by
; default, so no administrator prompt; the terms are accepted in the app on first open.

#ifndef AppVersion
  #error Pass /DAppVersion=<version>
#endif
#ifndef Arch
  #error Pass /DArch=x64 or /DArch=arm64
#endif
#ifndef Exe
  #error Pass /DExe=<path to storage-clinic.exe>
#endif

[Setup]
; Never change AppId: Windows uses it to recognise upgrades and the uninstaller.
AppId={{56211FA9-2361-4DB2-A2CE-281E7BEFC318}
AppName=Storage Clinic
AppVersion={#AppVersion}
AppVerName=Storage Clinic {#AppVersion}
AppPublisher=Storage Clinic
AppPublisherURL=https://github.com/blackfenzer/GarbagePurgeMax
AppUpdatesURL=https://github.com/blackfenzer/GarbagePurgeMax/releases
DefaultDirName={autopf}\Storage Clinic
DefaultGroupName=Storage Clinic
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
SetupIconFile=..\..\apps\desktop\assets\icon\icon.ico
UninstallDisplayIcon={app}\storage-clinic.exe
UninstallDisplayName=Storage Clinic
OutputBaseFilename=Storage-Clinic-{#AppVersion}-windows-{#Arch}-setup
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "storage-clinic.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Storage Clinic"; Filename: "{app}\storage-clinic.exe"
Name: "{autodesktop}\Storage Clinic"; Filename: "{app}\storage-clinic.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\storage-clinic.exe"; Description: "{cm:LaunchProgram,Storage Clinic}"; Flags: nowait postinstall skipifsilent
; The app's one-click update runs this setup silently; reopen the app when it finishes.
Filename: "{app}\storage-clinic.exe"; Flags: nowait skipifnotsilent

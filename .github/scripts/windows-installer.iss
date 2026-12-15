; Windows setup for Clinical (formerly Storage Clinic), built by .github/workflows/release.yml with Inno Setup 6:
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
AppName=Clinical
AppVersion={#AppVersion}
AppVerName=Clinical {#AppVersion}
AppPublisher=Clinical
AppPublisherURL=https://github.com/blackfenzer/GarbagePurgeMax
AppUpdatesURL=https://github.com/blackfenzer/GarbagePurgeMax/releases
; The install folder keeps its old name, so upgrades land where the app already is.
DefaultDirName={autopf}\Storage Clinic
DefaultGroupName=Clinical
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
UninstallDisplayName=Clinical
OutputBaseFilename=Storage-Clinic-{#AppVersion}-windows-{#Arch}-setup
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "storage-clinic.exe"; Flags: ignoreversion

[InstallDelete]
; Shortcuts from before the rename to Clinical.
Type: files; Name: "{autoprograms}\Storage Clinic.lnk"
Type: files; Name: "{autodesktop}\Storage Clinic.lnk"

[Icons]
Name: "{autoprograms}\Clinical"; Filename: "{app}\storage-clinic.exe"
Name: "{autodesktop}\Clinical"; Filename: "{app}\storage-clinic.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\storage-clinic.exe"; Description: "{cm:LaunchProgram,Clinical}"; Flags: nowait postinstall skipifsilent
; The app's one-click update runs this setup silently; reopen the app when it finishes.
Filename: "{app}\storage-clinic.exe"; Flags: nowait skipifnotsilent

; Zipper-R Windows installer (Inno Setup 6).
;
; Build:  ISCC.exe /DAppVersion=0.9.1 /DSourceExe=..\target\release\zipper-r.exe installer\zipper-r.iss
; (run from the repository root; THIRD-PARTY-NOTICES.txt must exist there, the release workflow generates it)
; The release workflow (.github/workflows/release.yml) does this and, when a code-signing
; certificate secret is set, also passes /DSign /Ssigntool="..." so the installer, the
; uninstaller and the program are all signed.

#define AppName "Zipper-R"
#ifndef AppVersion
  #define AppVersion "0.9.1"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\zipper-r.exe"
#endif

[Setup]
; A fixed id lets a newer installer upgrade an older install in place.
AppId={{B3F6A0C2-6F0B-4C3E-9E52-5A1F3A5E7D21}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Zipper-R
AppPublisherURL=https://github.com/nobleki-ai/Zipper-R
AppSupportURL=https://github.com/nobleki-ai/Zipper-R/issues
AppUpdatesURL=https://github.com/nobleki-ai/Zipper-R/releases
DefaultDirName={autopf}\Zipper-R
DefaultGroupName=Zipper-R
DisableProgramGroupPage=yes
SetupIconFile=..\assets\zipper-r.ico
UninstallDisplayIcon={app}\zipper-r.exe
UninstallDisplayName={#AppName}
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=zipper-r-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Installs for the current user without administrator rights; the person can choose "all users".
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
CloseApplications=yes
RestartApplications=no
#ifdef Sign
SignTool=signtool
SignedUninstaller=yes
#endif

[Tasks]
; Nothing is changed in the registry unless the person ticks it.
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: "shellmenu"; Description: "Add Zipper-R to the right-click &menu (Extract here, Compress to ZIP, ...)"; Flags: unchecked
Name: "shellassoc"; Description: "Open &archives with Zipper-R (zip, 7z, rar, tar, gz, iso, ...)"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "zipper-r.exe"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Zipper-R"; Filename: "{app}\zipper-r.exe"
Name: "{autoprograms}\Uninstall Zipper-R"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Zipper-R"; Filename: "{app}\zipper-r.exe"; Tasks: desktopicon

[Run]
; Per-user entries for the ticked tasks (the same code as Settings > Integration); no administrator rights needed.
Filename: "{app}\zipper-r.exe"; Parameters: "--register-shell --menu"; Flags: runhidden; Tasks: shellmenu
Filename: "{app}\zipper-r.exe"; Parameters: "--register-shell --assoc"; Flags: runhidden; Tasks: shellassoc
Filename: "{app}\zipper-r.exe"; Description: "Start Zipper-R"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Takes the right-click menu entries and file associations out of this user's registry
; (they are only there if they were added here or in Settings > Integration).
Filename: "{app}\zipper-r.exe"; Parameters: "--unregister-shell"; Flags: runhidden; RunOnceId: "RemoveZipperRShellEntries"

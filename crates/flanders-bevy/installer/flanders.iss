; Windows installer for Belfry (Inno Setup 6). Build it with build.ps1, which passes
; GameVersion, StageDirectory, OutputDirectory, GameIcon, WizardArt and WizardSmallArt.

; The game was called Flanders first. An older copy is recognised by its AppId and upgraded where it is.

[Setup]
AppId={{ABDEF3E7-1E4F-4268-AF4D-53EE28D5A1C7}
AppName=Belfry
AppVersion={#GameVersion}
AppPublisher=Belfry
AppPublisherURL=https://github.com/TijsDeBelie/flanders
AppSupportURL=https://github.com/TijsDeBelie/flanders/issues
DefaultDirName={localappdata}\Programs\Belfry
DefaultGroupName=Belfry
UsePreviousGroup=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile={#GameIcon}
UninstallDisplayIcon={app}\Belfry.exe
WizardStyle=modern
WizardImageFile={#WizardArt}
WizardSmallImageFile={#WizardSmallArt}
Compression=lzma2/fast
SolidCompression=yes
OutputDir={#OutputDirectory}
OutputBaseFilename=Belfry-Setup-x64
SetupLogging=yes

[Messages]
WelcomeLabel1=Welcome to Belfry
WelcomeLabel2=Setup will install Belfry and the assets it needs to play.%n%nA Belfry shortcut will be added to your Start menu.

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#StageDirectory}\*"; DestDir: "{app}"; Excludes: "\Flanders.exe"; Flags: ignoreversion recursesubdirs createallsubdirs
; The launcher with the old name, for who pinned it.
Source: "{#StageDirectory}\Flanders.exe"; DestDir: "{app}"; Flags: ignoreversion onlyifdestfileexists

[InstallDelete]
; The shortcuts with the old name: the new ones take their place.
Type: files; Name: "{autoprograms}\Flanders\Flanders.lnk"
Type: dirifempty; Name: "{autoprograms}\Flanders"
Type: files; Name: "{autodesktop}\Flanders.lnk"; Tasks: desktopicon

[Icons]
Name: "{group}\Belfry"; Filename: "{app}\Belfry.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Belfry"; Filename: "{app}\Belfry.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Belfry.exe"; Description: "Launch Belfry"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What the game's own updater leaves behind. Saves and settings live elsewhere and are kept.
Type: filesandordirs; Name: "{app}\.flanders-update"

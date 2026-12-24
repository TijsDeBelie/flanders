; Windows installer for Flanders (Inno Setup 6). Build it with build.ps1, which passes
; GameVersion, StageDirectory, OutputDirectory, GameIcon, WizardArt and WizardSmallArt.

[Setup]
AppId={{ABDEF3E7-1E4F-4268-AF4D-53EE28D5A1C7}
AppName=Flanders
AppVersion={#GameVersion}
AppPublisher=Flanders
AppPublisherURL=https://github.com/TijsDeBelie/flanders
AppSupportURL=https://github.com/TijsDeBelie/flanders/issues
DefaultDirName={localappdata}\Programs\Flanders
DefaultGroupName=Flanders
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile={#GameIcon}
UninstallDisplayIcon={app}\Flanders.exe
WizardStyle=modern
WizardImageFile={#WizardArt}
WizardSmallImageFile={#WizardSmallArt}
Compression=lzma2/fast
SolidCompression=yes
OutputDir={#OutputDirectory}
OutputBaseFilename=Flanders-Setup-x64
SetupLogging=yes

[Messages]
WelcomeLabel1=Welcome to Flanders
WelcomeLabel2=Setup will install Flanders and the assets it needs to play.%n%nA Flanders shortcut will be added to your Start menu.

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#StageDirectory}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Flanders"; Filename: "{app}\Flanders.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Flanders"; Filename: "{app}\Flanders.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Flanders.exe"; Description: "Launch Flanders"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What the game's own updater leaves behind. Saves and settings live elsewhere and are kept.
Type: filesandordirs; Name: "{app}\.flanders-update"

; The Windows installer. Built by packaging/windows.ps1 with Inno Setup 6.
; It installs for the current person only, so Windows does not ask for an administrator.
#ifndef Version
  #define Version "0.0.0"
#endif
#define Name "Aural Overdrive"
#define Exe "Aural Overdrive.exe"
#define Home "https://github.com/hydrainnit/aural-overdrive"

[Setup]
AppId={{6C1E2B1D-5B0A-4B39-9C5F-2F0A7D1E9A44}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Hydra
AppPublisherURL={#Home}
AppSupportURL={#Home}/issues
AppUpdatesURL={#Home}/releases
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#Name}
DefaultGroupName={#Name}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableReadyPage=yes
SourceDir=..
OutputDir=dist
OutputBaseFilename=Aural-Overdrive-{#Version}-windows-x64-setup
SetupIconFile=packaging\icon.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName={#Name}
WizardStyle=modern dark
WizardImageFile=packaging\art\side.bmp
WizardSmallImageFile=packaging\art\small.bmp
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
; AO holds this name while it runs, so the uninstaller can ask for it to be closed.
AppMutex=AuralOverdrivePlayer

[Messages]
WelcomeLabel1=Welcome to [name]
WelcomeLabel2=This puts [name/ver] on your computer, for you only. Your music stays where it is.
FinishedHeadingLabel=Ready to play
FinishedLabel=[name] is installed. Choose your music folder when it opens.
FinishedLabelNoIcons=[name] is installed. Choose your music folder when it opens.

[Tasks]
Name: desktopicon; Description: "Put a shortcut on the desktop"; Flags: unchecked

[Files]
Source: "dist\{#Name}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#Exe}"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
; After an update that AO started itself.
Filename: "{app}\{#Exe}"; Parameters: "--after-update"; Flags: nowait; Check: FromUpdate

[Code]
function FromUpdate: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:AOSTART|0}') = '1');
end;

{ An update starts while AO is still closing: give it time before Setup looks for it. }
function InitializeSetup: Boolean;
var
  N: Integer;
begin
  N := 0;
  while WizardSilent and CheckForMutexes('AuralOverdrivePlayer') and (N < 100) do
  begin
    Sleep(200);
    N := N + 1;
  end;
  Result := True;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Also remove your AO settings, playlists and listening history?' + #13#10 + #13#10 + 'Your music files are not touched either way.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\Aural Overdrive Player'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Aural Overdrive Player'), True, True, True);
    end;
end;

#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

#ifndef MyOutputName
  #define MyOutputName "musicrobo-windows-x64-setup"
#endif

[Setup]
AppId={{7E8B4C91-3D2A-4F6E-9B18-2A5D7C4E10F3}
AppName=Musicrobo
AppVersion={#MyAppVersion}
AppPublisher=Musicrobo
DefaultDirName={autopf}\Musicrobo
DefaultGroupName=Musicrobo
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no
LicenseFile=..\LICENSE-MIT
SetupIconFile=..\apps\studio-ui\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\musicrobo.exe
OutputDir=..\dist
OutputBaseFilename={#MyOutputName}

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\musicrobo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Musicrobo"; Filename: "{app}\musicrobo.exe"
Name: "{group}\Musicrobo Studio"; Filename: "{app}\musicrobo.exe"; Parameters: "--studio"
Name: "{group}\{cm:UninstallProgram,Musicrobo}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Musicrobo"; Filename: "{app}\musicrobo.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\musicrobo.exe"; Description: "{cm:LaunchProgram,Musicrobo}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Musicrobo');
  end;
end;

#define AppName "QuotaDock"
#ifndef AppVersion
#define AppVersion "0.1.0"
#endif
#define AppExeName "quota-dock.exe"

[Setup]
AppId={{A3D8FE7E-78DA-4D5F-91A5-C9B11CF06AB7}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=QuotaDock
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
OutputDir=..\target\installer
OutputBaseFilename=QuotaDockSetup-{#AppVersion}
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start QuotaDock when Windows starts"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExeName}"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent

[Code]
var
  DeleteUserData: Boolean;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Answer: Integer;
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    DeleteUserData := False;
    if not UninstallSilent then
    begin
      Answer := MsgBox(
        'Do you also want to delete QuotaDock configuration, cache, logs, and stored credentials for the current user?',
        mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2);
      DeleteUserData := Answer = IDYES;
    end;

    if DeleteUserData then
    begin
      Exec(ExpandConstant('{app}\{#AppExeName}'), '--purge-user-data', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
  end
  else if (CurUninstallStep = usPostUninstall) and DeleteUserData then
  begin
    DelTree(ExpandConstant('{userappdata}\QuotaTray'), True, True, True);
    DelTree(ExpandConstant('{localappdata}\QuotaTray'), True, True, True);
  end;
end;

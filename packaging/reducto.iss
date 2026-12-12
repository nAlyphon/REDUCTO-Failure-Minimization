#ifndef MyAppVersion
#define MyAppVersion "0.2.0"
#endif

[Setup]
AppId={{E78C6D6A-CC06-4772-9CFA-2D3B5186FD35}
AppName=REDUCTO
AppVersion={#MyAppVersion}
AppPublisher=nAlyphon
AppPublisherURL=https://github.com/nAlyphon/REDUCTO-Failure-Minimization
AppSupportURL=https://github.com/nAlyphon/REDUCTO-Failure-Minimization/issues
DefaultDirName={localappdata}\Programs\REDUCTO
DefaultGroupName=REDUCTO
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=REDUCTO-Setup-v{#MyAppVersion}-windows-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=reducto.ico
WizardImageFile=wizard.bmp
WizardSmallImageFile=wizard-small.bmp
LicenseFile=..\LICENSE
UninstallDisplayIcon={app}\reducto.exe
ChangesEnvironment=yes
CloseApplications=yes
RestartApplications=no
DisableWelcomePage=no

[Tasks]
Name: "addpath"; Description: "Add the REDUCTO command to your user PATH"; GroupDescription: "Command-line access:"

[Files]
Source: "..\target\release\reducto.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Code]
const
  OwnerKey = 'Software\nAlyphon\REDUCTO';
  OwnerValue = 'OwnedPathEntry';

function NormalizePath(Value: String): String;
begin
  Result := Trim(Value);
  if (Length(Result) >= 2) and (Result[1] = '"') and (Result[Length(Result)] = '"') then
    Result := Copy(Result, 2, Length(Result) - 2);
  while (Length(Result) > 3) and (Result[Length(Result)] = '\') do
    Delete(Result, Length(Result), 1);
  Result := Lowercase(Result);
end;

function NextPart(var Remaining: String; var HasMore: Boolean): String;
var
  Separator: Integer;
begin
  Separator := Pos(';', Remaining);
  if Separator = 0 then begin
    Result := Remaining;
    Remaining := '';
    HasMore := False;
  end else begin
    Result := Copy(Remaining, 1, Separator - 1);
    Delete(Remaining, 1, Separator);
    HasMore := True;
  end;
end;

function ContainsPath(Value, Directory: String): Boolean;
var
  Part: String;
  More: Boolean;
begin
  Result := False;
  repeat
    Part := NextPart(Value, More);
    if NormalizePath(Part) = NormalizePath(Directory) then begin
      Result := True;
      Exit;
    end;
  until not More;
end;

procedure RemoveOwnedPath;
var
  Owned, OldValue, Remaining, Part, NewValue: String;
  More, Removed, First: Boolean;
begin
  if not RegQueryStringValue(HKCU, OwnerKey, OwnerValue, Owned) then Exit;
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OldValue) then begin
    RegDeleteValue(HKCU, OwnerKey, OwnerValue);
    Exit;
  end;
  Remaining := OldValue;
  NewValue := '';
  Removed := False;
  First := True;
  repeat
    Part := NextPart(Remaining, More);
    if (not Removed) and (NormalizePath(Part) = NormalizePath(Owned)) then
      Removed := True
    else begin
      if not First then NewValue := NewValue + ';';
      NewValue := NewValue + Part;
      First := False;
    end;
  until not More;
  if Removed and (not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', NewValue)) then begin
    Log('Could not remove owned PATH entry.');
    Exit;
  end;
  RegDeleteValue(HKCU, OwnerKey, OwnerValue);
end;

procedure AddUserPath(Directory: String);
var
  OldValue, Owned, NewValue: String;
begin
  if RegQueryStringValue(HKCU, OwnerKey, OwnerValue, Owned) then begin
    if NormalizePath(Owned) <> NormalizePath(Directory) then RemoveOwnedPath;
  end;
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OldValue) then OldValue := '';
  if ContainsPath(OldValue, Directory) then Exit;
  if OldValue = '' then NewValue := Directory
  else if OldValue[Length(OldValue)] = ';' then NewValue := OldValue + Directory
  else NewValue := OldValue + ';' + Directory;
  if RegWriteExpandStringValue(HKCU, 'Environment', 'Path', NewValue) then begin
    if not RegWriteStringValue(HKCU, OwnerKey, OwnerValue, Directory) then begin
      RegWriteExpandStringValue(HKCU, 'Environment', 'Path', OldValue);
      Log('Could not record the PATH entry; previous PATH restored.');
    end;
  end else Log('Could not add REDUCTO to the user PATH.');
end;

procedure InitializeWizard;
begin
  WizardForm.Color := $E9EDEC;
  WizardForm.MainPanel.Color := $E9EDEC;
  WizardForm.WelcomePage.Color := $E9EDEC;
  WizardForm.FinishedPage.Color := $E9EDEC;
  WizardForm.InnerPage.Color := $E9EDEC;
  WizardForm.LicenseMemo.Color := $EDF1F0;
  WizardForm.LicenseMemo.Font.Color := $4D5048;
  WizardForm.ReadyMemo.Color := $EDF1F0;
  WizardForm.ReadyMemo.Font.Color := $4D5048;
  WizardForm.PageNameLabel.Font.Color := $4D5048;
  WizardForm.PageDescriptionLabel.Font.Color := $666A61;
  WizardForm.WelcomeLabel1.Font.Color := $4D5048;
  WizardForm.WelcomeLabel2.Font.Color := $666A61;
  WizardForm.FinishedHeadingLabel.Font.Color := $4D5048;
  WizardForm.FinishedLabel.Font.Color := $666A61;
  WizardForm.DirEdit.Color := $EDF1F0;
  WizardForm.DirEdit.Font.Color := $4D5048;
  WizardForm.TasksList.Color := $E9EDEC;
  WizardForm.TasksList.Font.Color := $4D5048;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpFinished then begin
    WizardForm.FinishedLabel.Caption :=
      'REDUCTO is ready. Open a new terminal and run reducto --help.' + #13#10#13#10 +
      'If you skipped PATH integration, run reducto.exe from the installation directory.';
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then begin
    if WizardIsTaskSelected('addpath') then AddUserPath(ExpandConstant('{app}'))
    else RemoveOwnedPath;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then RemoveOwnedPath;
end;

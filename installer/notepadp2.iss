; The NotepadP2 setup wizard, built by scripts/build-installer.ps1 with Inno Setup 6.
; It first asks whether to install for all users (C:\Program Files, needs admin rights) or for
; the current user only (no admin rights), and registers NotepadP2 as an app for the file types
; below. It never makes NotepadP2 the default: the last page offers to open Windows Settings,
; where the user chooses.
;
; Setup and uninstall close an open NotepadP2, which keeps all its text, and setup opens it
; again. Neither touches the notes and settings, in %APPDATA%\NotepadP2.

#ifndef AppVersion
  #error Run scripts/build-installer.ps1, which passes the version from Cargo.toml.
#endif

; The file types and the names Windows shows for them. Left out on purpose: web pages, svg, csv,
; and scripts that run on a double-click.
#define Count 24
#dim Ext[Count] {"txt", "log", "md", "markdown", "xml", "xsd", "xsl", "xslt", "config", "json", "jsonc", "ionapi", "sql", "yaml", "yml", "ini", "cfg", "conf", "toml", "properties", "env", "cs", "java", "css"}
#dim Kind[Count] {"Text document", "Log file", "Markdown document", "Markdown document", "XML file", "XML schema", "XSLT stylesheet", "XSLT stylesheet", "Configuration file", "JSON file", "JSON file", "ION API file", "SQL file", "YAML file", "YAML file", "Settings file", "Settings file", "Settings file", "Settings file", "Settings file", "Settings file", "C# source file", "Java source file", "CSS file"}
#define I 0
; "txt log md ..." for the command in RemoveUserEntries.
#define List ""
#sub AddToList
  #expr List = List + Ext[I] + " "
#endsub
#for {I = 0; I < Count; I++} AddToList

[Setup]
AppId={{60C78FA5-F787-43AE-BAFA-EBD48156E67A}
AppName=NotepadP2
AppVersion={#AppVersion}
AppPublisher=NotepadP2
VersionInfoVersion={#AppVersion}
SourceDir=..
OutputDir=target\installer
OutputBaseFilename=NotepadP2-setup-{#AppVersion}
SetupIconFile=assets\notepadp2.ico
UninstallDisplayIcon={app}\notepadp2.exe
UninstallDisplayName=NotepadP2
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\NotepadP2
; The folder follows the choice above. A free choice would let a "me only" install pick
; C:\Program Files, which fails with "access denied".
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
; For a NotepadP2 that PrepareToInstall below could not close. Setup opens it again itself.
CloseApplications=yes
RestartApplications=no
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Messages]
ConfirmUninstall=Do you want to uninstall %1?%n%nYour notes and settings stay on this PC, in the folder %%APPDATA%%\NotepadP2.
UninstalledAll=%1 is uninstalled.%n%nYour notes and settings are still in the folder %%APPDATA%%\NotepadP2. To open it, enter that address in File Explorer. If you install %1 again, your notes come back.
UninstalledMost=%1 is uninstalled, but some of its program files could not be removed. You can delete them yourself.%n%nYour notes and settings are still in the folder %%APPDATA%%\NotepadP2. To open it, enter that address in File Explorer. If you install %1 again, your notes come back.

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "target\x86_64-pc-windows-msvc\release\notepadp2.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
Name: "{autoprograms}\NotepadP2"; Filename: "{app}\notepadp2.exe"
Name: "{autodesktop}\NotepadP2"; Filename: "{app}\notepadp2.exe"; Tasks: desktopicon

[Registry]
; For each file type: how Windows opens it with NotepadP2, the icon, and the "Open with" list.
#sub FileType
Root: HKA; Subkey: "Software\Classes\NotepadP2.{#Ext[I]}"; ValueType: string; ValueData: "{#Kind[I]}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\NotepadP2.{#Ext[I]}\DefaultIcon"; ValueType: string; ValueData: "{app}\notepadp2.exe,0"
Root: HKA; Subkey: "Software\Classes\NotepadP2.{#Ext[I]}\shell\open\command"; ValueType: string; ValueData: """{app}\notepadp2.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.{#Ext[I]}"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.{#Ext[I]}\OpenWithProgids"; ValueType: string; ValueName: "NotepadP2.{#Ext[I]}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\Applications\notepadp2.exe\SupportedTypes"; ValueType: string; ValueName: ".{#Ext[I]}"; ValueData: ""
Root: HKA; Subkey: "Software\NotepadP2\Capabilities\FileAssociations"; ValueType: string; ValueName: ".{#Ext[I]}"; ValueData: "NotepadP2.{#Ext[I]}"
#endsub
Root: HKA; Subkey: "Software\Classes\Applications\notepadp2.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "NotepadP2"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\notepadp2.exe\shell\open\command"; ValueType: string; ValueData: """{app}\notepadp2.exe"" ""%1"""
; NotepadP2 on the Settings > Apps > Default apps page.
Root: HKA; Subkey: "Software\NotepadP2"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\NotepadP2\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "NotepadP2"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\NotepadP2\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A simple text editor."
#for {I = 0; I < Count; I++} FileType
; The last entry, so everything is in place before the user's own entries go.
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "NotepadP2"; ValueData: "Software\NotepadP2\Capabilities"; Flags: uninsdeletevalue; AfterInstall: RemoveUserEntries

[Run]
; runasoriginaluser: Settings and NotepadP2 open as the signed-in user, not as the admin that installed.
; A NotepadP2 that setup closed opens again: after the last page, so it does not cover that, or at
; once when there are no pages.
Filename: "{app}\notepadp2.exe"; Flags: nowait runasoriginaluser skipifnotsilent; Check: WasClosed
Filename: "{app}\notepadp2.exe"; Description: "Start NotepadP2"; Flags: postinstall nowait skipifsilent runasoriginaluser; Check: WasClosed
Filename: "{app}\notepadp2.exe"; Description: "Start NotepadP2"; Flags: postinstall nowait skipifsilent unchecked runasoriginaluser; Check: not WasClosed
Filename: "ms-settings:defaultapps?registeredAppMachine=NotepadP2"; Description: "Choose which files open in NotepadP2 by default (opens Windows Settings)"; Flags: postinstall shellexec skipifsilent runasoriginaluser; Check: IsAdminInstallMode
Filename: "ms-settings:defaultapps?registeredAppUser=NotepadP2"; Description: "Choose which files open in NotepadP2 by default (opens Windows Settings)"; Flags: postinstall shellexec skipifsilent runasoriginaluser; Check: not IsAdminInstallMode

[Code]
var
  { Setup closed an open NotepadP2, so it opens it again. }
  Closed: Boolean;

function WasClosed: Boolean;
begin
  Result := Closed;
end;

{ The number of open NotepadP2 windows that run the program Exe. With Ask, asks each to close,
  as a click on its X does. }
function CountOpen(const Exe: String; Ask: Boolean): Integer;
var
  Wmi, Found, Process: Variant;
  I, Code: Integer;
begin
  Result := 0;
  try
    Wmi := CreateOleObject('WbemScripting.SWbemLocator');
    Wmi := Wmi.ConnectServer('.', 'root\CIMV2');
    Found := Wmi.ExecQuery('SELECT ProcessId, ExecutablePath FROM Win32_Process WHERE Name = ''notepadp2.exe''');
    for I := 0 to Found.Count - 1 do begin
      Process := Found.ItemIndex(I);
      { The path is Null for a process of another user. }
      if not VarIsNull(Process.ExecutablePath) then
        if CompareText(Process.ExecutablePath, Exe) = 0 then begin
          Result := Result + 1;
          if Ask then
            Exec(ExpandConstant('{sys}\taskkill.exe'), '/PID ' + IntToStr(Process.ProcessId), '', SW_HIDE,
              ewWaitUntilTerminated, Code);
        end;
    end;
  except
    { It ended meanwhile, or this PC does not list its programs. }
    Log('Could not list the open programs: ' + GetExceptionMessage);
  end;
end;

{ Closes the NotepadP2 windows that run Exe, and waits until they have kept their text, which can
  take 10 seconds when the disk is slow. True when there was one. }
function CloseOpen(const Exe: String): Boolean;
var
  Tries: Integer;
begin
  Result := CountOpen(Exe, True) > 0;
  Tries := 0;
  while Result and (Tries < 40) and (CountOpen(Exe, False) > 0) do begin
    Sleep(500);
    Tries := Tries + 1;
  end;
end;

{ The program that opens files in NotepadP2 now: '"C:\folder\notepadp2.exe" "%1"' without the rest. }
function RegisteredExe: String;
begin
  Result := '';
  if RegQueryStringValue(HKCR, 'Applications\notepadp2.exe\shell\open\command', '', Result) then begin
    Delete(Result, 1, 1);
    Result := Copy(Result, 1, Pos('"', Result) - 1);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  Closed := CloseOpen(ExpandConstant('{app}\notepadp2.exe'));
  { A copy in another folder closes too: while it is open, files do not open in the new one. }
  if CloseOpen(RegisteredExe) then
    Closed := True;
end;

{ Windows puts a user's own entries before those for all users. An install for all users therefore
  removes the ones of the user who started setup, such as those of a copy that was registered by
  hand. The names are the same, so what the user chose as default stays, and opens the new copy. }
procedure RemoveUserEntries;
var
  Reg: String;
  Code: Integer;
begin
  if not IsAdminInstallMode then
    Exit;
  Reg := ExpandConstant('{sys}\reg.exe delete HKCU\Software\');
  { As the user who started setup, because the admin who allowed it can be somebody else. }
  if not ExecAsOriginalUser(ExpandConstant('{cmd}'), '/d /c "for %e in ({#List}) do (' +
      Reg + 'Classes\NotepadP2.%e /f & ' +
      Reg + 'Classes\.%e\OpenWithProgids /v NotepadP2.%e /f) & ' +
      Reg + 'Classes\Applications\notepadp2.exe /f & ' +
      Reg + 'NotepadP2 /f & ' +
      Reg + 'RegisteredApplications /v NotepadP2 /f"', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Log('Could not remove the entries of the user: ' + SysErrorMessage(Code));
end;

{ Inno Setup calls this after the user said yes and before anything is removed. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Exe: String;
begin
  if CurUninstallStep <> usAppMutexCheck then
    Exit;
  Exe := ExpandConstant('{app}\notepadp2.exe');
  CloseOpen(Exe);
  while CountOpen(Exe, False) > 0 do
    if SuppressibleMsgBox('NotepadP2 is still open. Close it, and then select Retry.', mbError, MB_RETRYCANCEL,
        IDCANCEL) = IDCANCEL then
      Abort;
end;

; Glass Window — Inno Setup 6 script (milestone 5c, docs/stage-5-plan.md §6).
; Targets Inno Setup 6.x (runner image carries 6.7.1).
;
; Build (CI, repo root, after `cargo build --release`):
;     iscc installer\glass.iss        (iscc is preinstalled on the runner image;
;                                      the choco fallback in README is a no-op)
; Output: installer\glass-setup.exe  (OutputDir=. is relative to this script).
; Expects the release binary at ..\target\release\glass.exe
; (bin name `glass` per crates/shell/Cargo.toml [[bin]]).
;
; Names/paths are owner-confirmed: product "Glass Window", per-user install to
; {localappdata}\Programs\GlassWindow, Run value "GlassWindow", MIT licence.
; All name-related values hang off the #defines — a rename is a one-line change.
;
; NOT compiled locally (iscc forbidden here); first CI run proves syntax.
; installer\README-installer.md lists every construct at risk and its fallback.

#define MyAppName "Glass Window"
#define MyAppExeName "glass.exe"
#define MyAppId "GlassWindow"
#define MyAppPublisher "Glass Window contributors"  ; PLACEHOLDER — TBD for owner
#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"         ; keep in sync with [workspace.package];
; CI may override the version: iscc /DMyAppVersion=...
#endif

; %LOCALAPPDATA%\<MyDataDir> — the app's data dir (config.toml, gate.cred, taskbar.txt,
; gate.txt, crash.txt, notify.txt). The Glass Desktop -> Glass Window rename landed in
; de0cf7e, so this matches app::dir(). If app::dir() ever moves again, change here.
#define MyDataDir "GlassWindow"

[Setup]
AppId=GlassWindow
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
; Per-user install (§6.2): no admin needed for the files; the owner can still choose
; to elevate at the UAC dialog so the auto sign-in option is offered.
DefaultDirName={localappdata}\Programs\{#MyAppId}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile=LICENSE.txt
; F12: one-line profile-mismatch warning on a wizard page.
InfoBeforeFile=WARNING.txt
OutputDir=.
OutputBaseFilename=glass-setup
UninstallDisplayName={#MyAppName}
; The uninstall entry is written by Inno (UninstallString automatic): per-user
; (HKCU\...\Uninstall) when the install ran without elevation, all-users (HKLM) when
; it ran elevated — 5d's smoke test should look in both hives.

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
; §6.2: offered only when the install runs elevated; silent installs skip it
; (unchecked by default AND the [Code] post-install step refuses when WizardSilent).
; Selecting it makes the post-install step run `glass.exe --autologon set` in a
; console (see [Code] / CurStepChanged). The owner types the account name and the
; password twice there, echo off (5b's secret()); the password never touches this
; script, an argument, or a log.
; Description carries the F3 KB-grade warning (plaintext in the registry, remotely
; readable; Sysinternals Autologon as the safer alternative).
Name: "autologon"; Check: AutoLogonTaskAllowed; Flags: unchecked; Description: "Set up automatic sign-in at boot. Warning: Windows then stores your password in the registry in PLAIN TEXT (HKLM\...\Winlogon\DefaultPassword), readable remotely by the Authenticated Users group — you accepted this at stage 4. A safer alternative is the Sysinternals Autologon tool, which stores the password as an LSA secret instead; you can also skip this and run ""glass.exe --autologon set"" later."

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
; Ship the licence text beside the exe (§6: installer shows and copies it).
Source: "LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
; §5.1 / §6.2: start with Windows, on by default. HKCU, no elevation. Value name
; "GlassWindow" — the same value 5b's `--autostart on|off|status` manages.
; Inno removes the value again on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#MyAppId}"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue
; F11: marker recording that the owner chose auto sign-in at this install, so the
; [Code] post-install step can run it and capture the exit code ([Run] cannot).
; Written only when the task is selected; removed by the [Code] step right after use
; and by Inno's uninstall undo regardless.
Root: HKCU; Subkey: "Software\{#MyAppId}"; ValueType: string; ValueName: "AutoLogonChosen"; ValueData: "1"; Flags: uninsdeletevalue; Tasks: autologon

[Icons]
; §6.2: Start Menu folder + desktop shortcut, both named with the product name.
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"

[UninstallDelete]
; §6.3 step 5: transient runtime state is ALWAYS removed — a stale gate.txt would make
; a reinstall raise the gate forever. Missing files are skipped without error.
; config.toml and gate.cred are deliberately NOT here: kept by default, wiped only on
; request (see [Code]).
Type: files; Name: "{localappdata}\{#MyDataDir}\taskbar.txt"
Type: files; Name: "{localappdata}\{#MyDataDir}\gate.txt"
Type: files; Name: "{localappdata}\{#MyDataDir}\crash.txt"
Type: files; Name: "{localappdata}\{#MyDataDir}\notify.txt"
; the .tmp halves of the atomic config and credential writes, if a write died mid-way
Type: files; Name: "{localappdata}\{#MyDataDir}\config.toml.tmp"
Type: files; Name: "{localappdata}\{#MyDataDir}\gate.cred.tmp"

[Code]
{ Minimal Pascal — no wizard pages. Every construct below is standard Inno 6.x but
  none was compiled; README-installer.md lists the fallbacks. }

const
  { Bounded waits as probe counts, not milliseconds: Pascal Script has no clock
    to measure against, and each probe spawns a small tasklist that itself takes
    roughly 100-300 ms, so 100 probes is about a 15 s graceful budget and 40
    probes about a 6 s confirmation budget. Bounded either way - the uninstall
    cannot hang. }
  QuitProbes = 100;
  KillProbes = 40;

{ The auto sign-in task exists only when the install is elevated (§6.2). }
function AutoLogonTaskAllowed: Boolean;
begin
  Result := IsAdminInstallMode;
end;

{ The silent wipe signal is an environment variable, not a command parameter:
  GetEnv is plain documented Inno and cannot touch the command line at all. The
  first silent design read the tail through GetCmdTail; run 55's trace showed the
  uninstaller dying right there, so the read is gone for good. }

{ F10: true while ANY glass.exe process runs — main and the guard share the image
  name, and a surviving guard would restart glass mid-uninstall. Probed via
  tasklist|findstr so the answer is just the exit code (0 = found): no output
  parsing, no file round-trips. }
function GlassRunning: Boolean;
var
  RC: Integer;
begin
  RC := 0;
  Exec(ExpandConstant('{cmd}'),
    '/c tasklist /NH | findstr {#MyAppExeName}',
    '', SW_HIDE, ewWaitUntilTerminated, RC);
  Result := (RC = 0);
end;

{ F10: bounded wait — returns True only if the process is actually gone. }
function WaitForGlassExit(Probes: Integer): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to Probes do
    if not GlassRunning then begin
      Result := True;
      Break;
    end;
end;

{ Trace: append a fixed marker line to a temp file via one tiny cmd, so a CI run
  can say exactly how far the uninstaller got before it stopped. Bounded by
  construction - each call is a single echo. Markers are single letters. }
procedure Trace(const Msg: string);
var
  RC: Integer;
begin
  RC := 0;
  Exec(ExpandConstant('{cmd}'),
    '/c echo ' + Msg + '>> "%TEMP%\glass-uninstall-trace.txt"', '', SW_HIDE, ewWaitUntilTerminated, RC);
end;

{ The earliest point this script can observe is the step event itself - Inno 6
  has no separate uninstall-initialize event to hook. If the trace file is
  missing entirely, the uninstaller stopped before this code ever ran. }

{ F11: run the auto sign-in wizard in a REAL console and capture glass's exit code.
  Plain `cmd /c glass.exe` is broken here: glass.exe is windows-subsystem in release
  (main.rs:2), and cmd /c does not wait for GUI-subsystem children — the console
  would die (taking secret()'s stdin with it) before the owner types anything, and
  no exit code would survive. `start /wait` makes cmd wait for the GUI child, keep
  the console alive for the whole password exchange, and propagate its exit code.
  Silent installs never get here (§6.2). }
procedure RunAutoLogonWizard;
var
  Exe, Chosen: string;
  RC: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Software\{#MyAppId}', 'AutoLogonChosen', Chosen) then
    Exit;
  RegDeleteValue(HKCU, 'Software\{#MyAppId}', 'AutoLogonChosen');
  Exe := ExpandConstant('{app}\{#MyAppExeName}');
  RC := 0;
  Exec(ExpandConstant('{cmd}'),
    '/c start "" /wait "' + Exe + '" --autologon set',
    '', SW_SHOW, ewWaitUntilTerminated, RC);
  if RC <> 0 then
    MsgBox('Automatic sign-in was NOT set up (glass.exe exited with code ' + IntToStr(RC) +').' + #13#10 +
      'Most common causes: the password was mistyped or the two entries did not match,' + #13#10 +
      'or Windows refused the change.' + #13#10 +
      'You can try again any time by running "glass.exe --autologon set" from a terminal.' + #13#10 +
      'Everything else about the install succeeded.',
      mbError, MB_OK);
end;

{ §6.3, reordered per audit finding F10. Runs at usUninstall — before ANY file is
  deleted, so the installed glass.exe still exists — in one place so the order is exactly:
  bounded --quit -> WAIT for the process to exit -> taskkill /F (main AND guard,
  same image name) -> bounded confirmation -> loud warning if still alive (never a
  silent "proceed") -> --restore (now nothing can re-hide the taskbar) ->
  --autologon off -> keep-or-wipe settings. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Exe, DataDir, LeftOver: string;
  RC: Integer;
  RemoveEverything: Boolean;
begin
  Trace('A');
  if CurUninstallStep <> usUninstall then
    Exit;
  Exe := ExpandConstant('{app}\{#MyAppExeName}');

  { 1. graceful quit — the app's own ask is bounded (~2 s window search); the WAIT
       below is what makes the step bounded in truth, not the post itself. }
  RC := 0;
  Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, RC);
  Trace('B');

  { 2. wait for the process to actually exit. }
  if not WaitForGlassExit(QuitProbes) then
  begin
    { 3. still alive after the budget: force. /IM matches the image name, so the
          guard dies with the main process — it must not survive to restart glass. }
    RC := 0;
    Exec(ExpandConstant('{cmd}'), '/c taskkill /F /IM {#MyAppExeName}', '', SW_HIDE, ewWaitUntilTerminated, RC);
    if not WaitForGlassExit(KillProbes) then
      MsgBox('Glass Window could not be closed, even with a forced kill.' + #13#10 +
        'The uninstall will continue, but files still in use may cause errors.' + #13#10 +
        'If that happens: open Task Manager, end any "glass" processes, and run the' + #13#10 +
        'uninstaller again.',
        mbError, MB_OK);
  end;
  Trace('C');

  { 4. taskbar restored with the taskbar note removed — and nothing left running
       that could re-hide it (keep_hidden lives in the now-dead processes). }
  RC := 0;
  Exec(Exe, '--restore', '', SW_HIDE, ewWaitUntilTerminated, RC);
  Trace('D');

  { 5. clear auto sign-in (5b: deletes the four Winlogon values if present; needs
       admin — the uninstall is elevated when the install was). A non-zero exit
       (e.g. a clear that itself failed while elevated) is deliberately ignored:
       the loud probe below is what catches a password that survived. }
  RC := 0;
  Exec(Exe, '--autologon off', '', SW_HIDE, ewWaitUntilTerminated, RC);
  Trace('E');

  { F1: a non-elevated uninstall cannot clear HKLM, and the off branch then exits 0
    having deleted nothing. The password value is readable without elevation, so
    probe it here and warn loudly instead of letting a plaintext password walk away
    with the uninstall. On the elevated path step 5 already cleared it, so the
    probe stays silent and the uninstall proceeds uninterrupted. }
  if RegQueryStringValue(HKLM, 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon', 'DefaultPassword', LeftOver) then
    MsgBox('Auto sign-in is STILL configured for this PC.' + #13#10 +
      'The uninstaller ran without elevation, so it could not clear the Winlogon keys.' + #13#10 +
      'To remove them: open a terminal as Administrator and run' + #13#10 +
      'glass.exe --autologon off, or use the Sysinternals Autologon tool.' + #13#10 +
      'Until then Windows will keep signing this user in automatically.',
      mbError, MB_OK);
  Trace('F');

  { 6. §6.3 step 5: keep config.toml + gate.cred by default; "remove everything" on
       request. The old design branched on WizardSilent here - run 57's trace
       proved that READING it kills the uninstaller (S lands, neither branch
       does), which is why runs 51-57 all died in this block. The branch now
       keys off environment variables an unattended caller sets instead:
       GLASS_REMOVECONFIG=1 - wipe the two files (5d's second pass);
       GLASS_UNATTENDED=1 - keep by default and never ask (CI, scripts).
       Neither set - the interactive owner gets the yes/no question (Inno 6
       cannot put a checkbox on its standard uninstall confirmation; the dialog
       is the v1 substitute). }
  DataDir := ExpandConstant('{localappdata}\{#MyDataDir}');
  Trace('H');
  RemoveEverything := False;
  Trace('S');
  if GetEnv('GLASS_REMOVECONFIG') = '1' then
  begin
    Trace('W');
    RemoveEverything := True;
  end
  else if GetEnv('GLASS_UNATTENDED') = '1' then
  begin
    Trace('U');
  end
  else
  begin
    Trace('N');
    RemoveEverything :=
      (FileExists(DataDir + '\config.toml') or FileExists(DataDir + '\gate.cred')) and
      (MsgBox('Also remove your Glass Window settings and Glass password?' + #13#10 +
        'config.toml and gate.cred are kept by default, so a reinstall finds everything ' +
        'as you left it.', mbConfirmation, MB_YESNO) = IDYES);
    Trace('M');
  end;
  Trace('P');
  if RemoveEverything then
  begin
    if FileExists(DataDir + '\config.toml') then
      DeleteFile(DataDir + '\config.toml');
    if FileExists(DataDir + '\gate.cred') then
      DeleteFile(DataDir + '\gate.cred');
    { The data directory itself is left behind (now empty) — simplest and harmless;
      a reinstall rewrites defaults. }
  end;
  Trace('G');
end;

{ F11: after the wizard finishes, run the auto sign-in console if the owner opted in. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and not WizardSilent then
    RunAutoLogonWizard;
end;

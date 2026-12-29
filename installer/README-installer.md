# Glass Window installer — milestone 5c notes

Companion to `installer/glass.iss` (Inno Setup 6, runner image carries 6.7.1). Drafted
2026-12-28 in worktree `wt-5c-installer`; updated same day for the de0cf7e rename
(Glass Desktop → Glass Window) and the security-audit findings F10/F11/F12/F3.
**Nothing here was compiled or run locally** — iscc is not installed on the authoring machine
and installing it is forbidden; CI's iscc step is the proof, and it has been green on this branch.

## Files

| File | What it is |
|---|---|
| `installer/glass.iss` | The Inno Setup 6 script (name per plan §6.1 — canonical). |
| `installer/LICENSE.txt` | MIT text the installer shows (wizard page) and copies to `{app}`. Copyright line: **PLACEHOLDER, TBD for owner** ("Glass Window contributors"). |
| `installer/WARNING.txt` | Shown via `InfoBeforeFile` — the F12 one-line profile-mismatch warning. |

The installer milestone itself modified no existing repo file. Build (CI, repo root, after release build):
`iscc installer\glass.iss` → `installer\glass-setup.exe`.

## How each §6 requirement is covered

| §6 requirement | Where in `glass.iss` | Notes |
|---|---|---|
| Per-user install of `glass.exe` to `{localappdata}\Programs\GlassWindow`, no admin for files | `DefaultDirName={localappdata}\Programs\{#MyAppId}`; `PrivilegesRequired=admin` + `PrivilegesRequiredOverridesAllowed=dialog` (exactly §6.2) | Source `..\target\release\glass.exe` (bin `glass` per `crates/shell/Cargo.toml`). The dialog lets the owner pick files-only (no admin) or elevate for auto sign-in; `WARNING.txt` (F12) rides on the info page. |
| Start Menu + desktop shortcuts named "Glass Window" | `[Icons]`: `{group}\Glass Window` and `{autodesktop}\Glass Window` | One `#define` (`MyAppName`) carries the name, per §6.2. |
| HKCU Run value `GlassWindow` | `[Registry]` `HKCU\...\CurrentVersion\Run`, `ValueName: GlassWindow` → `{app}\glass.exe`, `uninsdeletevalue` | Same value 5b's `--autostart on\|off\|status` manages (§5.1); on by default; Inno undoes it on uninstall (§6.3 step 3). |
| Uninstall entry, standard per-user location | Inno writes it (`AppId=GlassWindow` → `..._is1`, `UninstallString`, display name, version, publisher) | **Caveat:** HKCU when the install ran without elevation, HKLM when elevated (CI silent installs run elevated). 5d probes both hives. |
| Optional elevated auto sign-in step | `[Tasks] autologon` (`Check: AutoLogonTaskAllowed` → `IsAdminInstallMode`: elevated only) + marker `[Registry]` value + `[Code] RunAutoLogonWizard` at `ssPostInstall` | Launches `cmd /c start "" /wait "{app}\glass.exe" --autologon set` so the owner types account name + password twice in a visible console via 5b's `secret()` (echo off). Exit code captured; non-zero → clear `MsgBox` (F11). Silent installs skip: task unchecked by default, marker absent, and `[Code]` refuses when `WizardSilent`. Password never touches the script, arguments, or logs. |
| KB-grade auto sign-in warning (F3) | `[Tasks]` description | States: plaintext `DefaultPassword` in HKLM Winlogon, **remotely readable by the Authenticated Users group**; names **Sysinternals Autologon** (LSA secret) as the safer alternative; offers skip-and-run-later. |
| Uninstall order (§6.3) + F10 robustness | `[Code] CurUninstallStepChanged(usUninstall)` — see F10 below; Run value + shortcuts by Inno's undo | All glass.exe steps run before any file deletion, in one place, so the order is exactly as audited. |
| Keep `config.toml` + `gate.cred` by default; "remove everything" option | Same `[Code]` step: interactive yes/no dialog; silent wipes only with the `GLASS_REMOVECONFIG=1` environment variable | **Deviation, flagged:** Inno 6 cannot add a checkbox to its standard uninstall confirmation without custom-page `[Code]`; the dialog is the v1 substitute. |
| Always remove transient files | `[UninstallDelete]` `Type: files`: `taskbar.txt`, `gate.txt`, `crash.txt`, `notify.txt` under `{localappdata}\GlassWindow` | Unconditional; missing files skipped. |
| Licence: MIT, shown/copied | `LicenseFile=LICENSE.txt` + `[Files]` copy to `{app}` | The MIT text now also lives at the repo root (`LICENSE.txt`); the installer keeps its own copy under `installer/` and `glass.iss` points `LicenseFile` at that copy. |

Data dir: `{#MyDataDir}` = `"GlassWindow"`, verified against `app::dir()`
(`crates/shell/src/app.rs:59-60` at de0cf7e). The rename is done; if the data dir ever
moves again, this one `#define` follows.

## Audit findings — what changed

### F10 (MAJOR — uninstall robustness): reworked
`--quit` only posts a message (bounded ~2 s window search) and nothing waited for
process exit; a wedged instance survived, `--restore` was undone by `keep_hidden`
within 1 s, and the locked `glass.exe` could not be deleted. The three `[UninstallRun]`
lines are **gone**; the whole sequence now lives in `[Code]` at `usUninstall` (before
any file deletion, so `{app}\glass.exe` still exists):

1. `Exec` `{app}\glass.exe --quit` (the app's own ask; bounded).
2. **Wait for the process to actually exit** — `WaitForGlassExit(QuitProbes)` polls
   `GlassRunning`, which probes `cmd /c tasklist /NH | findstr glass.exe` and reads
   only the exit code (0 = found). No output parsing, no temp files.
3. Still alive → `taskkill /F /IM glass.exe` — `/IM` matches the image name, so **the
   guard dies with the main process** (it would otherwise restart glass mid-uninstall).
   Then a bounded confirmation wait (`KillProbes` probes, about 6 s).
4. Still alive after the force → **loud `MsgBox`** ("could not be closed… end any glass
   processes and run the uninstaller again") — the uninstall proceeds only with an
   explicit warning, never silently; Inno's own file-in-use handling catches the rest.
5. `--restore` — now nothing survives to re-hide the taskbar.
6. `--autologon off` — now idempotent: nothing configured exits 0; configured-but-not-
   elevated warns on stderr and exits 0 (open question 5, resolved). The installer
   ignores the exit code regardless; a failing elevated delete is the only non-zero
   path.
7. Probe HKLM Winlogon for a leftover `DefaultPassword`, with a loud warning if auto
   sign-in survived a non-elevated uninstall.
8. Keep-or-wipe settings, then `[UninstallDelete]` transient files (unchanged).

### F11 (MAJOR — wizard console): verified and fixed
The old `cmd /c ""{app}\glass.exe" --autologon set"` was broken twice over: `cmd /c`
does **not wait for GUI-subsystem children** (release `glass.exe` is windows-subsystem
per `main.rs:2`), so the console — and `secret()`'s stdin with it — died before the
owner typed anything, and no exit code survived. New wrapper:
`cmd /c start "" /wait "{app}\glass.exe" --autologon set`:

- `cmd.exe` is a console app → Windows gives it a fresh console; `start /wait` keeps
  that console alive for the whole password exchange and **waits for the GUI child**;
- launched via `Exec(..., SW_SHOW, ewWaitUntilTerminated, RC)` from `[Code]`, so the
  console is visible (not hidden), `glass.exe` attaches through `main.rs:52`
  (`AttachConsole(ATTACH_PARENT_PROCESS)` — the parent, cmd, has a console), and the
  exit code comes back to Inno;
- non-zero exit → `MsgBox` explaining the common causes (mismatched/typo'd password,
  refusal) and how to retry (`glass.exe --autologon set` from a terminal). The
  success path closes the console cleanly; on failure the detail text in the console
  flashes by, which is why the MsgBox tells the owner how to see it again.

**CI cannot exercise this interactive path** — §8.2's dummy-password test pipes stdin
inside a console the test itself controls; the wizard's console launch, the visible
`start /wait` behaviour, and the failure MsgBox are **owner-checked** (add to the §8.3
hand-check list in 5d).

### F12 (MINOR — elevated-vs-per-user mismatch): documented
Elevating with **different credentials** installs files and the HKCU Run key into the
OTHER profile. v1 handling: `installer\WARNING.txt` (shown via `InfoBeforeFile` on a
wizard page) warns to install as the user who will run Glass Window and explains the
no-elevate option; this notes file documents it too. Full prevention (detecting the
profile mismatch) is out of scope for v1.

### F3 (MINOR — KB-grade warning): added
The `[Tasks]` description now carries the full warning: plaintext `DefaultPassword`
under `HKLM\...\Winlogon`, remotely readable by the Authenticated Users group, and the
Sysinternals Autologon tool (LSA secret) as the safer alternative.

## Risky syntax (cannot verify locally) — list and fallbacks

Standard Inno 6.x constructs. CI compiles the script green. If a future `iscc` run fails:

1. `IsAdminInstallMode` (task `Check:`) — if absent: drop the `Check:`; 5b's
   `--autologon set` refuses cleanly without admin anyway.
2. `[Tasks] Check:` parameter — if unsupported: same fallback as (1).
3. `Flags: uninsdeletevalue` on `[Registry]` — if the flag name is wrong: Inno's
   default undo of installer-written values likely still covers the Run value;
   otherwise add `glass.exe --autostart off` to the uninstall `[Code]` sequence.
4. `CurUninstallStepChanged` / `TUninstallStep` / `usUninstall` — if absent: move the
   sequence into `InitializeUninstall()` (it runs before the uninstall proceeds).
5. `CurStepChanged` / `TSetupStep` / `ssPostInstall` — if absent: the auto sign-in
   launch can move back to a `[Run]` entry (`Tasks: autologon`, `Flags: postinstall`)
   at the cost of losing the exit-code MsgBox.
6. `Exec` + `ewWaitUntilTerminated` + `SW_HIDE`/`SW_SHOW` — if the wait-flag or
   ShowCmd constants are wrong: `Exec`'s ShowCmd takes plain integers (0 = hide,
   1 = show); the wait flag may be spelled `ewWaitUntilTerminated` vs an enum name —
   check the Inno 6.7.1 Pascal Script help.
7. `RegQueryStringValue` / `RegDeleteValue` (marker read/delete) — if `RegDeleteValue`
   is absent: skip the delete; the marker is removed by Inno's uninstall undo anyway,
   and a stale marker can only re-trigger the wizard on a *repair* (harmless, visible).
8. `IntToStr` / `ParamStr`-in-uninstaller — all long-standing
   Inno Pascal primitives; if any fails, the affected piece degrades as per items
   4–7. The earlier risk list also named `GetTickCount` and `AnsiSameText`; both
   are gone from the script (Pascal Script has no clock, and the case-insensitive
   compare was replaced by `Pos(UpperCase(...))`). **Caveat, proven by runs 55/57: reading `WizardSilent` in the uninstaller [Code] kills it** (exit 1, nothing deleted), so the config block no longer reads it and branches on the `GLASS_REMOVECONFIG` / `GLASS_UNATTENDED` environment variables instead; the one remaining `WizardSilent` read is in `CurStepChanged` (setup context), which the silent installs prove safe.
9. `tasklist /NH | findstr glass.exe` probe — verified by reasoning (findstr exit 0 =
   found, 1 = not; no filter means no INFO line; `/NH` suppresses the header). If the
   probe misbehaves on the runner, the fallback is the WMI/PowerShell probe or simply
   skipping the graceful wait and going straight to `taskkill /F` (still bounded, less
   polite).
10. `[UninstallDelete] Type: files` on a missing file — expected to skip silently;
    if it errors, plant the files in 5d's smoke test anyway (it does) and guard by
    removing the entries for files the app always writes.

## 5d — bounded smoke checks for the installer (plan §8) — DRAFT SECTION

Appended to `.github/smoke.ps1` (or a sibling script) **after** the existing app smoke
(ends with taskbar back, no glass process). §8.1 rules: every process gets an explicit
bounded wait with `throw`; **never** a bare `-Wait`; `live_glass = false`; runner is
elevated and throwaway; the block ends with the machine as it started.

Helper:

```powershell
function Wait-Exit($p, [int]$ms, [string]$what) {
  if (-not $p.WaitForExit($ms)) {
    try { $p.Kill() } catch {}
    throw "hung: $what (no exit within ${ms}ms)"
  }
  $p.WaitForExit()
  return $p.ExitCode
}
```

Steps (mirrors §8.2's installer section):

0. **Compiler guard (no-op on current images):**
   `if (-not (Get-Command iscc -ErrorAction SilentlyContinue)) { choco install innosetup -y; refresh $env:Path }`
   Build: `$p = Start-Process iscc -ArgumentList 'installer\glass.iss' -PassThru -NoNewWindow; Wait-Exit $p 300000 'iscc'`;
   assert exit 0 and `installer\glass-setup.exe` exists; upload as artifact beside `glass.exe` (§6.4).
1. **Seed settings** so the keep-policy is observable:
   `New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\GlassWindow" | Out-Null; Set-Content "$env:LOCALAPPDATA\GlassWindow\config.toml" "# ci-sentinel"`
   (also plant `gate.cred` sentinel and `taskbar.txt` — step 5 checks all three).
2. **Silent install:**
   `$p = Start-Process .\installer\glass-setup.exe -ArgumentList '/SILENT','/SUPPRESSMSGBOXES','/NORESTART' -PassThru; Wait-Exit $p 180000 'setup'`; assert exit 0.
3. **Present after install:**
   - `glass.exe` and `LICENSE.txt` in `$env:LOCALAPPDATA\Programs\GlassWindow`;
   - Start Menu `$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Glass Window\Glass Window.lnk`;
   - desktop `([Environment]::GetFolderPath('Desktop') + '\Glass Window.lnk')`;
   - Run key `(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').GlassWindow` ends with `glass.exe`;
   - uninstall entry in **both** `HKCU:\...\Uninstall\GlassWindow_is1` and `HKLM:\...\Uninstall\GlassWindow_is1` (+ `WOW6432Node` under HKLM); `UninstallString` non-empty;
   - auto sign-in **not** set: `--autologon status` non-zero; the four Winlogon values absent.
4. **Installed copy runs headlessly:** `--version` → 0 (bounded 30 s);
   `--credential-status` → 1 on a fresh runner (bounded 30 s). Neither opens a hangable window.
5. **Uninstall, default policy:** run `UninstallString` + `/SILENT /SUPPRESSMSGBOXES`
   via `Start-Process -PassThru` + `Wait-Exit $p 240000` (longer bound: the uninstaller
   now waits for/forces glass itself — F10 — so give it room, but still bounded). Assert:
   - shortcuts gone; Run value gone; Winlogon values still absent;
   - `$env:LOCALAPPDATA\Programs\GlassWindow` gone;
   - planted `taskbar.txt` gone (`[UninstallDelete]` fired);
   - `Get-Process glass -ErrorAction SilentlyContinue` → null;
   - **`config.toml` kept** with the sentinel (§6.3 default-keep); `gate.cred` kept.
   - Optional F10-specific: start `glass.exe` before uninstalling (it hides the
     taskbar), then uninstall — assert the taskbar is back afterwards and no glass
     process survives. This exercises the quit→wait→kill→restore chain for real.
6. **Second pass — remove everything:** reinstall silently, then UninstallString +
   `/SILENT /SUPPRESSMSGBOXES` with `GLASS_REMOVECONFIG=1` in the environment (the `[Code]` silent wipe switch), bounded
   as in step 5. Assert `config.toml` and `gate.cred` gone, transient files gone.
   *Status: the smoke does not exercise this pass yet; it runs the keep path only
   (`GLASS_UNATTENDED=1`). The wipe switch is owner-checked in the live test.*
7. **Cleanup — machine as it started:** remove leftovers under
   `$env:LOCALAPPDATA\GlassWindow` and `$env:LOCALAPPDATA\Programs\GlassWindow`; assert
   Run value, uninstall keys, shortcuts, Winlogon values all absent; no `glass` process.

**Not CI-checkable (§8.3 → HANDOFF):** real reboot into auto sign-in; Microsoft-account
`DefaultUserName` form; live blur; UAC/SmartScreen; the interactive yes/no
"remove everything" dialog (CI exercises the keep path, `GLASS_UNATTENDED=1`); **and per F11: the auto sign-in
wizard console path** — CI's piped-stdin test runs inside a console the test controls,
so the wizard's `start /wait` console, the visible typing exchange, and the failure
MsgBox are owner-checked only.

## Open questions for the parent

1. **Copyright holder** for `installer/LICENSE.txt` — placeholder "Glass Window
   contributors", **TBD for owner**.
2. ~~`MyDataDir` naming~~ — **RESOLVED**: rename landed (de0cf7e); `app::dir()` is
   `%LOCALAPPDATA%\GlassWindow` (verified `app.rs:59-60`); `#define MyDataDir
   "GlassWindow"` matches.
3. **Uninstall entry hive** — accept Inno's behaviour (HKCU when not elevated, HKLM
   when elevated; 5d probes both), or force per-user another way? §6.2's admin+dialog
   choice is implemented as written; Inno 6 offers no direct way to force HKCU.
4. **"Remove everything" as yes/no dialog instead of §6.3's checkbox** — accepted for
   v1 (Inno 6 limitation)? Silent wipe path is the `GLASS_REMOVECONFIG=1` environment variable (5d step 6);
   the CI smoke exercises the keep path (`GLASS_UNATTENDED=1`) only.
5. ~~**5b suggestion:** `--autologon off` idempotent undo~~ — **RESOLVED**: implemented
   in `crates/shell/src/main.rs`; nothing configured exits 0, configured-but-not-
   elevated warns on stderr and exits 0.
6. **Publisher string** — placeholder "Glass Window contributors", **TBD for owner**.
7. ~~Repo-root `LICENSE` — move at merge~~ **RESOLVED**: the root `LICENSE.txt`
   landed; `glass.iss` still uses the installer-local copy via `LicenseFile=LICENSE.txt`.
8. **F10 residual:** if `taskkill /F` cannot kill (integrity mismatch — elevated glass,
   non-elevated uninstaller), the uninstall warns loudly and proceeds; Inno's
   file-in-use retry then handles the locked exe. Acceptable for v1?

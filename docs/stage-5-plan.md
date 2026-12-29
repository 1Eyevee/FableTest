# Stage 5 plan: settings window, installer, uninstaller, start with Windows

Status: in progress — §10's questions are answered; 5a, 5b and 5c are building in parallel worktrees on branch `stage-5-installer`.
This is the plan for the last build stage before the guide: a settings window that edits the
config, the start-with-Windows and auto sign-in mechanism the stage 4 plan left to stage 5, and
the installer and uninstaller that put `glass.exe` on the owner's PC — built and tested on
GitHub's Windows machines only, per HANDOFF.md.

## 1. Context

From HANDOFF.md:

- Stage 5 is "Settings window, installer, uninstaller, start with Windows". Stages 1–4 are
  built and smoke-tested; stage 4's gate awaits the owner's first live test.
- The owner accepted the stage 4 sign-in approach: Windows signs in automatically at boot
  (`AutoAdminLogon`), and the full-screen glass gate covers the already-unlocked session.
  The auto sign-in password is set **by the owner at stage-5 install time**; no agent ever
  sees or stores it anywhere else.
- The gate's credential (`gate.cred`, salted PBKDF2, `crates/shell/src/auth.rs`) is separate
  from the Windows/Microsoft-account password and stays that way.
- Safety rules that survive everything stage 5 does: Ctrl+Alt+Shift+W brings Windows back at
  any time (registered on the host window, `crates/shell/src/win.rs:266`); the guard restarts
  the shell after crashes and stays off after three quick crashes
  (`crates/core/src/guard.rs`, `LIMIT = 3`, `HEALTHY = 60`); the note of what the taskbar was
  like is written to `%LOCALAPPDATA%\GlassWindow\taskbar.txt` *before* it is hidden and
  removed when the taskbar comes back.
- The product name and the licence are still open: this plan uses the working name
  "Glass Window" and the MIT placeholder throughout, and flags both in §10.
- Hard limits: build in the cloud only; nothing is installed, run, or changed on the owner's
  PC by agents; verification is CI-only (GitHub Actions `windows-latest`: `cargo fmt --all
  --check`, `cargo clippy --workspace --all-targets --locked` with `RUSTFLAGS=-Dwarnings`,
  `cargo test --workspace --locked`, release build, then `.github/smoke.ps1` on a GPU-less
  machine with `live_glass = false`). Nothing in the smoke test may hang — a hung process
  fails the run.
- The `windows` crate is pinned `=0.62.2` and `Cargo.lock` must stay untouched: new features
  go only in `crates/shell/Cargo.toml`. Every windows-rs API and registry path used below was
  verified against the crate source in the local cargo registry; see §11 for the citations.

What exists to build on (all read for this plan):

- `crates/core/src/config.rs` — the settings model: `Config { name, dock { pins, icon,
  magnify }, live_glass, wallpaper, signin { enabled, picture } }`, TOML in and out
  (`parse` clamps `dock.icon` to 24–96, `to_text`), round-trip tested.
- `crates/shell/src/app.rs` — `App` holds `cfg: Config` and paints from it; the config is
  loaded at `app.rs:278` (`dir()/config.toml`, defaults written if absent) and saved by
  `App::save` at `app.rs:1422` (`dir().join("config.toml")` + `to_text()`). `dir()` is
  `%LOCALAPPDATA%\GlassWindow` (`app.rs:59`). The `Act` enum (`app.rs:105`) is what clicks
  ask for; the logo menu is a `Menu` of rows `Option<(String, Act)>` built around
  `app.rs:688` ("Sleep", "Lock for real", "Back to Windows"). Windows like `Controls`,
  `Launch`, `Find` are structs in `app.rs` drawn each frame — the settings window follows
  that pattern.
- `crates/shell/src/win.rs` — one registered message per ask (`GlassWindowQuit`,
  `GlassWindowWinKey`, `GlassWindowOpenLauncher`, `GlassWindowOpenControls`,
  `GlassWindowNotify`, `GlassWindowGate`, `GlassWindowVolume`, `win.rs:186`–`209`), each
  with an `ask_*` function that finds the host window and posts to it, retrying for two
  seconds (`notify`, `win.rs:442`). The host window also registers the Ctrl+Alt+Shift+W
  hotkey and the session watch.
- `crates/shell/src/main.rs` — CLI dispatch on the first argument (`main.rs:55`), the
  single-instance mutex (`main.rs:170`), the guard spawn (`main.rs:178`), and `secret()`:
  one line of input with the console echo silenced (`main.rs:147`) — the pattern the
  installer reuses so a password is typed once, by the owner, and never echoed or logged.
- `crates/shell/src/signin.rs:201` — the gate process re-reads `config.toml` itself each
  time it is raised, so config changes to the sign-in section apply to the next gate
  without a restart.

## 2. Binding decisions (from stage 4 — not relitigated here)

| Decision | What stage 5 must do |
|---|---|
| Auto sign-in at boot via `AutoAdminLogon` (HKLM `SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon`: `AutoAdminLogon`, `DefaultUserName`, `DefaultPassword`, `DefaultDomainName`) | The installer sets these, elevated, with the password typed **by the owner at install time**. No agent sees or stores it. The uninstaller clears them. |
| The gate is a cover over an already-unlocked session; `gate.cred` (salted PBKDF2) is separate from the Windows password | Unchanged. The settings window edits `signin.enabled` / `signin.picture` only; it never touches `gate.cred` (that stays `--set-credential`). |
| Ctrl+Alt+Shift+W hatch, the guard's 3-strikes rule, the `taskbar.txt` note | Untouched by every mechanism below; the uninstall path explicitly restores the taskbar before removing files. |
| Name and licence are open | Working name "Glass Window" and MIT placeholder everywhere; both flagged in §10. |

## 3. Milestone split

One pull request per milestone, into `main`, as in stage 4:

| PR | Contents |
|---|---|
| **5a** | Settings window: pure row model and change classification in `glass-core`; the glass settings window in `glass-desktop`; menu item, `--settings` flag, and the registered-message ask. |
| **5b** | Start with Windows and auto sign-in: `crates/shell/src/autostart.rs` (registry read/write/undo for the Run key and the Winlogon keys), `--autostart` / `--autologon` CLI flags, the settings window's start-with-Windows toggle. |
| **5c** | Installer and uninstaller: Inno Setup script, CI build step, shortcuts, optional auto sign-in page, uninstall behaviour (taskbar restored, keys and shortcuts removed, settings kept by default). |
| **5d** | CI verification and docs: the installer checks in `smoke.ps1` (bounded, no hangs), HANDOFF.md updated, the owner's hand-check list written down. |

## 4. Milestone 5a — the settings window

### 4.1 `crates/core/src/settings.rs` (new, pure, unit-tested)

The window edits fields of `Config`, and some edits apply while it runs while others need a
restart. That split is decided here, as a pure function, and tested — the same style as
`guard.rs` and the stage 4 state machine:

- A row model: which fields the window shows, in order, and of what kind. Stage 5 v1 shows
  the five the config already exposes beyond the dock: `name` (text), `wallpaper` (a preset
  choice — `aurora`, `dusk`, `moss`, `paper` — or a path of its own), `live_glass` (toggle),
  `signin.enabled` (toggle), `signin.picture` (a path). The dock's pins, icon size and
  magnification stay where they are (right-click on the dock manages pins today); adding
  them here is a fast-follow, not a blocker (§10 question 7).
- `changes(old: &Config, new: &Config) -> Changes` with `live: Vec<Field>` and
  `restart: Vec<Field>`:
  - **live** — `name`, `wallpaper`, `signin.enabled`, `signin.picture`. The app paints from
    `self.cfg` every frame, so changing the field and saving is enough; and the gate process
    re-reads `config.toml` each time it is raised (`signin.rs:201`), so the sign-in fields
    reach the next gate without a restart either.
  - **restart** — `live_glass`. It is read once, when the bar, dock and sheet windows are
    built (`Glass::new`, `app.rs:284`–`298`); changing it under a running window would mean
    rebuilding every glass window, which stage 5 does not do. The window says "restart
    needed" and offers the restart path of 4.4.
- Clamping and validation reuse `Config::parse` (the icon clamp stays as it is); the row
  model rejects nothing that `parse` would not.

Tests: a change to each field lands in the right list; an empty diff is empty; a mixed diff
splits correctly. No Windows code.

### 4.2 The window itself (`crates/shell/src/app.rs`)

A `Settings` struct beside `Controls` and `Launch` (`app.rs:184`–`197` pattern): a `Glass`
window plus the row states (which row has focus, the edited values as a `Config` clone).

- Built from the existing pieces: `win::glass(x, y, w, h, true)` (`win.rs:281` —
  `WS_EX_NOREDIRECTIONBITMAP`, top-most, and `keys: true` so it may take the keyboard),
  centred on the primary screen at a fixed size (about 560 × 460 units, in 1/96 inch like
  everything else), raised with `win::focus` (`win.rs:390` — `ShowWindow` +
  `SetForegroundWindow`, the same call the menu and launcher use). Behind it the desktop
  sheet, so the host backdrop brush gives the real blur; with `live_glass = false` it falls
  back to the painted tint, as everywhere.
- Painted with the existing Direct2D surfaces (`gfx.rs`): one row per field — a label, a
  text field, a toggle, or a preset picker — in the glass style of the launcher's field.
  The sign-in picture and wallpaper paths are text fields the owner can paste into; a
  "Browse…" file dialog (`IFileOpenDialog`) is a fast-follow — its `windows` feature is not
  enabled today and it is not needed to edit the config (§10 note).
- Keyboard and mouse, consistent with the launcher and search field: the window takes the
  keyboard when raised; Tab and the arrow keys move between rows; typing edits the focused
  row; Enter saves; Escape closes without saving; clicking another window closes it, like
  the menu does on `WM_ACTIVATE` inactive. While it is up, the Win key hook and the Alt+Tab
  hook stay quiet the way they do for the launcher (the gate already taught this pattern).

### 4.3 How it is raised

Three ways, all following existing patterns:

- **A menu item.** A new `Act::Settings` (`app.rs:105`) and a "Settings…" row in the logo
  menu beside "Lock for real" and "Back to Windows" (`app.rs:688`–`696`).
- **A CLI flag.** `glass --settings` in the dispatch of `main.rs:55`, following
  `--launcher` / `--controls`: it calls a new `win::ask_settings()`.
- **The registered message.** `GlassWindowOpenSettings` registered in `win::register`
  (`win.rs:211`–`241`, added to the `IDS` array), an `ask_settings()` beside `ask_gate()`
  (`win.rs:433`), and the message becomes an event in the queue like the others — the
  window procedure only queues, the loop in `app::run` drains. `notify()`'s two-second
  retry for the host window comes for free.

The search field's "settings" hits can route to the same ask later; not required here.

### 4.4 Saving, and what a restart means

- Saving goes through the existing path: edit a clone of `Config`, and on Save write
  `dir().join("config.toml")` with `to_text()` — exactly `App::save` (`app.rs:1422`) — then
  apply the live fields to `self.cfg` so the next frame shows them.
- The restart fields (`live_glass`) need the program to run again. The cleanest path reuses
  the guard that already exists: the window's "Apply and restart" saves the config and ends
  the process with a dedicated non-zero exit code, and `guard::restart` (`guard.rs:17` —
  any code but 0, under the strike limit) starts it again with `--strikes`, the way a crash
  restart works today (`main.rs:204`–`223`). Two things to disclose: a restart that happens
  within 60 seconds of the last start counts as a quick crash (`HEALTHY = 60`), and three of
  those in a row would make the guard give up — the safe outcome, since the guard restores
  the taskbar before deciding. If that ever bites, the manual path remains: `--quit`, then
  the Start Menu shortcut. v1 may ship with the manual note only and add the exit-code
  restart as a fast-follow; either is honest, and the plan recommends the exit-code path
  because it reuses tested machinery.

## 5. Milestone 5b — start with Windows and auto sign-in

### 5.1 `crates/shell/src/autostart.rs` (new, Windows)

Two separate mechanisms, because they answer two separate questions: *what starts glass at
logon* (the Run key, per user, no admin) and *whether Windows asks for a password first*
(auto sign-in, machine-wide, admin, the owner's password).

**The Run key — start with Windows, both modes.**
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `GlassWindow`, of the installed
`glass.exe` full path. This is the start-with-Windows mechanism whether or not auto sign-in
is on: with auto sign-in, Windows logs the owner in and the Run key starts glass; without
it, the owner signs in as usual and the Run key still starts glass. It needs no elevation
(HKCU), it is one value the uninstaller removes, and CI can write, read and delete it on a
runner. The stage 4 plan already left this choice to stage 5 ("the Run/scheduled-task
entry"); the scheduled-task-at-logon alternative stays a fast-follow if the Run key's
startup proves too slow or too flashy on the owner's PC — the boot flash itself is the
accepted price of keeping Explorer as the shell.

**The Winlogon keys — auto sign-in, installer-only.**
`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon`, four `REG_SZ` values, exactly
as Microsoft documents them (KB 324737, §11): `AutoAdminLogon` = `"1"`, `DefaultUserName`,
`DefaultPassword`, and `DefaultDomainName` (left empty on a non-domain machine — the doc
says it is for domain joins). Two facts from the same doc shape the design:

- If `DefaultPassword` is missing, Windows flips `AutoAdminLogon` back to `0` — so the
  installer must write the password and the switch together, or not at all.
- The password sits in the registry in plain text and is readable by anything running as the
  owner. The owner accepted this at stage 4; the plan says it again in §9 rather than hide
  it.

Writing HKLM needs admin, so these keys are only ever written by the elevated installer
(5c), never by the running app. Reading and clearing them is offered to the app because the
uninstaller and the settings window both need status:

- `--autostart on|off|status` — the Run key. No elevation, ever. The settings window's
  "Start with Windows" toggle calls this (5a's window gains the row in 5b).
- `--autologon status` — reads the four Winlogon values and reports whether auto sign-in is
  set (0 = set, like `--credential-status`'s exit-code style).
- `--autologon off` — deletes `AutoAdminLogon`, `DefaultUserName`, `DefaultPassword`,
  `DefaultDomainName` (delete each value if present; never fail on a missing one). Needs
  admin; without it, the flag says so and exits non-zero. The uninstaller runs this.
- `--autologon set` — asks for the account name (defaulting to the current one) and the
  password **twice**, typed at a console with the echo off, through the existing `secret()`
  (`main.rs:147`), then writes the four values. The password is never an argument, never in
  a file, never logged; `secret()` already silences the echo and trims the line. Needs
  admin. The installer calls this (5c) so the owner types the password once, at install.

Elevation is checked with `IsUserAnAdmin()` (`windows` crate, `Win32::UI::Shell` — feature
already enabled in `crates/shell/Cargo.toml`; §11). `GetTokenInformation` with
`TokenElevation` (`Win32::Security`, feature already enabled) is the backup if `IsUserAnAdmin`
ever misbehaves; one is enough, the plan names `IsUserAnAdmin` as primary.

### 5.2 Interaction with the guard and the safety rules

- The Run key starts `glass.exe` like any launch: `main.rs` takes the single-instance
  mutex, restores the taskbar note if one stands, spawns the guard (`main.rs:178`–`182`),
  and runs. The guard's rule is unchanged (`guard.rs`), and its restart path already honours
  `gate.txt` (stage 4d).
- Ctrl+Alt+Shift+W is registered on the host window at start (`win.rs:266`–`274`) whatever
  started the process, so the hatch survives auto sign-in, the Run key, and guard restarts
  alike.
- The taskbar note: written before hiding, removed on restore, exactly as today. The
  uninstaller's job (5c) is to end glass cleanly — `--quit` — so the note is removed and the
  taskbar is back before any file goes.

### 5.3 The undo path, in one place

`--autologon off` plus removal of the Run value plus `--quit` is the whole undo: auto sign-in
off, glass not started at logon, taskbar restored, note removed. The uninstaller composes
exactly these (5c); nothing else needs undoing.

## 6. Milestone 5c — installer and uninstaller

### 6.1 The packaging choice: Inno Setup 6, recommended

`installer/glass.iss` (new folder `installer/`), compiled on CI with `iscc`. Reasoning
against the alternatives:

- **Inno Setup** — one declarative script: `[Files]` for `glass.exe`, `[Icons]` for the
  Start Menu and desktop shortcuts, an uninstall entry with `UninstallString` written
  automatically, `[Registry]` for the Run key (and for values the uninstall undoes),
  `PrivilegesRequired` / `PrivilegesRequiredOverridesAllowed` for the elevation choice,
  `/SILENT /SUPPRESSMSGBOXES /NORESTART` for CI, and wizard pages where the owner types the
  auto sign-in password. It is the standard tool for a small Windows program like this.
- **NSIS** — does the same job but every step is hand-written script; more code to get
  wrong for no gain here.
- **WiX / MSI** — XML-heavy, and MSI's per-user install story is awkward for a program that
  lives in `%LOCALAPPDATA%` and writes HKCU keys; overkill.
- **A plain script + shortcuts** — no uninstall entry, no elevation handling, no silent
  mode; the owner would uninstall by hand. Rejected.

Availability on CI: **confirmed** — the `windows-latest` image (Windows Server 2025) carries
Inno Setup 6.7.1 and Chocolatey 2.8.0 preinstalled (verified from the actions/runner-images
readme). The CI step still guards cheaply: `iscc /?` first, falling back to
`choco install innosetup -y` only if the compiler is missing — normally a no-op.

### 6.2 What the installer does

- **Elevation.** `PrivilegesRequired=admin` with `PrivilegesRequiredOverridesAllowed=dialog`:
  the owner can install without admin (files and Run key only) or let UAC elevate for the
  auto sign-in step. The auto sign-in page is offered only when the install runs elevated;
  silent installs skip it entirely (auto sign-in stays off — CI and scripted installs never
  set it).
- **Files.** `glass.exe` to `{localappdata}\Programs\GlassWindow` — per-user, recommended
  (§10 question 3). No system files, no DLLs, nothing registered beyond the keys below.
- **Shortcuts.** Start Menu folder "Glass Window" with the app, and a desktop shortcut;
  both named with the working name until the owner chooses (§10 question 1). One
  `#define` in the `.iss` carries the name so the change is a single line later.
- **Run key.** `[Registry]` writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`,
  value `GlassWindow`, to the installed exe path — start with Windows, on by default at
  install, toggleable afterwards in the settings window (5b) and removable by the
  uninstaller.
- **Auto sign-in (optional, interactive, elevated).** A wizard page explains the trade the
  owner already accepted (plain-text password in the registry; the gate is a cover) and asks
  whether to set it up. If yes, the installer runs the installed
  `glass.exe --autologon set` in a console window; the owner types the account name and the
  password twice there, echo off, via `secret()` (5b). The password never appears in the
  `.iss`, on a command line, in a log, or anywhere else — the installer only starts the
  program that asks. `main.rs` already attaches to the parent console (`main.rs:52`), so the
  console window the owner sees is the one Inno opened.
- **Uninstall entry.** AppId, display name, version, publisher (placeholder until the name
  and licence are decided), and the `UninstallString` Inno writes itself.

### 6.3 What the uninstaller does, in order

1. End glass cleanly: run the installed `glass.exe --quit` (and `--restore` as a belt-and-
   braces second step) so the guard is gone, the taskbar is back, and `taskbar.txt` is
   removed before anything else. `--quit` waits for the running copy today; the uninstall
   step is bounded with a timeout (§8) so a wedged copy cannot hang the uninstall.
2. Clear auto sign-in: `glass.exe --autologon off` (deletes the four Winlogon values; needs
   the elevated uninstall to have admin — Inno's uninstall runs elevated when the install
   did).
3. Remove the Run value (`GlassWindow` under HKCU `...\CurrentVersion\Run`).
4. Remove the Start Menu and desktop shortcuts and the uninstall entry (Inno does the last
   two itself; the `[Registry]` Run value and the Winlogon values are removed by the flags
   and steps above).
5. **The fate of `%LOCALAPPDATA%\GlassWindow` — recommendation: keep it.** `config.toml`
   and `gate.cred` are the owner's settings and their Glass password; deleting them on
   uninstall would silently reset everything and could lock the owner out of their own gate
   on a reinstall. The transient state files (`taskbar.txt`, `gate.txt`, `crash.txt`,
   `notify.txt`) are removed regardless — they are runtime state, not settings, and a stale
   `gate.txt` would make a reinstall raise the gate forever. A wizard checkbox "also remove
   my settings and Glass password" offers the clean wipe for owners who want it (§10
   question 4). The program folder `{localappdata}\Programs\GlassWindow` is removed.

### 6.4 CI build step

`ci.yml` gains, after the release build: compile `installer/glass.iss` with `iscc` (or the
choco fallback), and upload `glass-setup.exe` as an artifact beside `glass.exe`. The smoke
test (§8) then installs from that very artifact, so what CI verifies is what the owner gets.

## 7. Milestone 5d — CI verification and docs

- The installer checks go into `.github/smoke.ps1` (or a second script called from the same
  job, if `smoke.ps1` grows too long — the plan does not mind which, as long as the steps
  are bounded and the job fails on any hang). Details in §8.
- HANDOFF.md updated at the end of 5d: stage 5 state, the new flags (`--settings`,
  `--autostart`, `--autologon`), what the installer does and does not do, the uninstall
  behaviour, and the owner's hand-check list — the items CI cannot verify (§8.3), written
  plainly, as HANDOFF has done for every stage.
- The stage 6 guide (pictures and all) picks up from there; this plan deliberately leaves it
  alone.

## 8. CI verification strategy

### 8.1 The rules the new steps follow

- **Bounded, always.** Every process the smoke test starts gets an explicit wait with a
  timeout — `$p = Start-Process ... -PassThru; if (-not $p.WaitForExit(120000)) { throw
  'hung' }` — never a bare `-Wait` on anything that could wedge. A hung process fails the
  run, so every new step must have a deadline and a `throw`.
- **The runner is elevated and throwaway.** Writing HKLM and HKCU keys, installing and
  uninstalling, is fine there; none of it touches the owner's PC.
- **Existing steps stay as they are.** The installer checks are appended after the current
  app smoke (which ends with the taskbar back and no glass process), and the installer steps
  clean up after themselves so the job ends as it does today.
- **`live_glass = false` stays.** The settings window is checked for layout and behaviour
  only, like everything else on a GPU-less machine.

### 8.2 What CI can check

The settings window (5a):

- `glass --settings` with no copy running ends cleanly (like `--lock` does today — the ask
  gives up after its retry window); with a copy running, the window appears (screenshot,
  `live_glass = false` painting), Escape puts it away, and a saved edit lands in
  `config.toml` (the step writes a known value, checks the file, restores).
- The restart path: changing `live_glass` in the window and taking "Apply and restart" ends
  with the process back up and the new value in force — or, if v1 ships the manual note
  only, the step checks the note is shown and `--quit` + relaunch works.

Start with Windows and auto sign-in (5b), all through the app's own flags so CI exercises
the exact code the installer uses:

- `--autostart on` → the HKCU Run value exists (`Get-ItemProperty`); `--autostart status`
  → 0; `--autostart off` → gone.
- `--autologon status` with nothing set → not set. Then the HKLM write path, exercised with
  a **dummy** password piped to stdin (the runner is disposable; `secret()` reads piped
  input fine — `GetConsoleMode` fails on a pipe and the line is still read):
  `"ci-user`nci-dummy`nci-dummy" | glass --autologon set` → `--autologon status` → set, and
  `reg query` of the four Winlogon values shows `AutoAdminLogon = 1` and the dummy
  `DefaultPassword`. Then `--autologon off` (elevated runner) → all four gone. This proves
  `RegCreateKeyExW` / `RegSetValueExW` / `RegQueryValueExW` / `RegDeleteValueW` against the
  real key, with the real code.
- Without elevation the same commands refuse cleanly (non-zero exit, a message) — checkable
  by running them as a non-elevated process if the runner allows it; if not, documented as
  owner-checked.

Installer and uninstaller (5c), from the CI-built artifact:

- Silent install: `glass-setup.exe /SILENT /SUPPRESSMSGBOXES /NORESTART`, bounded wait.
  Then check: `glass.exe` in `{localappdata}\Programs\GlassWindow`; the Start Menu and
  desktop shortcuts exist; the HKCU Run value exists; the uninstall entry exists with a
  working `UninstallString`; silent install did **not** set auto sign-in (`--autologon
  status` → not set; the four Winlogon values absent).
- The installed copy runs: `glass --version` exits 0; `glass --credential-status` exits 1
  (no credential on a fresh runner). Neither opens a window that could hang.
- Uninstall: run the `UninstallString` silently, bounded. Then check: shortcuts gone; Run
  value gone; Winlogon values gone; the program folder gone; `taskbar.txt` absent; no glass
  process; and `%LOCALAPPDATA%\GlassWindow\config.toml` **kept** (the default-keep policy,
  §6.3) — with a second pass using the "remove everything" option checking it is then gone.
- The whole installer sequence is one appended block in `smoke.ps1`, after the existing
  checks, ending with the machine as it started (taskbar visible, no keys, no shortcuts).

### 8.3 What CI cannot verify — the owner's hand-check list

Said plainly, as HANDOFF requires:

- **A real reboot into auto sign-in.** The runner is never rebooted into the flow; CI proves
  the keys are written and read correctly, not that Windows logs the owner in. The owner
  must reboot once and watch: Windows signs in, glass covers the session, the gate stands.
- **The Microsoft-account username.** Whether `DefaultUserName` should be the account's
  email, its local name, or something else on the owner's machine is a first-boot check;
  the installer defaults it to the current account name and the owner corrects it (re-run
  `--autologon set`) if Windows disagrees. Microsoft's doc notes `DefaultUserName` can be
  rewritten by a different-user interactive logon — a known wrinkle, disclosed.
- **Live blur.** As every stage: the runner has no graphics card; the owner sees the glass
  first.
- **UAC prompts and SmartScreen.** An unsigned installer will meet both on the owner's PC;
  that is expected and is the owner's call to proceed. CI cannot rehearse it.
- **The foreground lock** around `SetForegroundWindow` for the settings window and the gate
  — one click re-focuses, as stage 4 documented.

## 9. Risks

| Risk | Mitigation |
|---|---|
| The auto sign-in password sits in the registry in plain text, readable by anything running as the owner | Accepted by the owner at stage 4 and repeated here, not hidden; the uninstaller clears all four values; the doc says it in the installer's wizard page and in HANDOFF. |
| Auto sign-in silently stops working (a logon-banner policy disables it; a different-user logon rewrites `DefaultUserName` — both from Microsoft's doc) | Documented; the Run key still starts glass after a manual sign-in, so the desktop is never left uncovered-by-choice; `--autologon set` re-runs in seconds. |
| The guard's 3-strikes rule counts settings restarts as quick crashes | A restart under 60 s counts; three in a row makes the guard give up — and giving up restores the taskbar, the safe outcome. Disclosed; the manual restart path remains. |
| The Run key starts glass before the desktop is ready, adding to the boot flash | The flash is the accepted price of keeping Explorer as the shell; a scheduled-task-at-logon start is the fast-follow if the flash proves worse than stage 4 predicted. |
| An unsigned installer frightens the owner's PC (SmartScreen) | Expected; the owner runs the installer themselves, per the hard limit; HANDOFF says what to click. |
| Inno Setup is not on the runner image | Resolved: confirmed preinstalled (6.7.1 on the windows-2025 image, per the runner-images readme); the `iscc /?` guard and choco fallback stay as a cheap no-op safety. |
| The uninstaller hangs on a wedged glass copy | Every uninstall step is bounded with a timeout and a `throw`; `--quit`/`--restore` run first so the taskbar comes back even if the rest fails. |

## 10. Open questions for the owner

**Owner answers, recorded:** (1) The name is **Glass Window** — confirmed, and the rename has landed in the code and docs. (2) Licence: **MIT**, confirmed. (3) Install location: **per-user**, `{localappdata}\Programs\GlassWindow`, confirmed. (4) Uninstall **keeps** `config.toml` and `gate.cred` by default, with a "remove everything" checkbox, confirmed. (5) Deferred as recommended — auto sign-in stays installer-only in v1. (6) and (7) stand as written. The items below are kept for history.

1. **The name.** "Glass Window" is a working name; it lives in `APP`
   (`crates/core/src/lib.rs`), the config's `name`, the shortcuts, and the installer. When
   the owner chooses, it is a handful of one-line changes — but the installer and the
   shortcuts should be built with the real name before the owner installs, so the question
   should be answered before 5c is merged.
2. **The licence.** `Cargo.toml` says MIT as a placeholder, not as the owner's decision
   (HANDOFF). The repository is public; nothing should be published under a licence the
   owner has not chosen. Ask before the first release artifact leaves CI.
3. **Install location.** Recommended: per-user, `{localappdata}\Programs\GlassWindow` — no
   admin needed for the files, the Run key is HKCU, and it matches where the program's
   data already lives. The alternative (Program Files) needs admin for everything and buys
   nothing here. Confirm the recommendation.
4. **Uninstall keeps the settings.** Recommended: keep `config.toml` and `gate.cred` by
   default, with a "remove everything" checkbox (§6.3). Confirm, or say if a clean wipe
   should be the default.
5. **Auto sign-in from the settings window later?** Turning it on needs admin and the
   password; v1 keeps it installer-only, with the settings window showing status and a
   "turn off" that also needs elevation. A future version could relaunch elevated from the
   window. Defer, unless the owner wants it now.
6. **The Microsoft-account username at first boot** (§8.3): the owner must confirm on their
   PC which `DefaultUserName` Windows accepts; the installer defaults to the current
   account name.
7. **Settings window scope, v1.** The five fields of §4.1 plus the start-with-Windows toggle
   (5b). The dock's pins, icon size and magnification, and a file-picker for paths are
   fast-follows. Confirm nothing else is expected in v1.

## 11. What was verified, and against what

Every windows-rs API and registry fact used above, checked before writing:

**The `windows` crate, =0.62.2**, source at
`C:\Users\mndro\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows-0.62.2`:

- `src\Windows\Win32\System\Registry\mod.rs` (1869 lines, all linked against
  `advapi32.dll`):
  - `RegCreateKeyExW` (line 84) — `hkey: HKEY`, subkey `Param<PCWSTR>`, options,
    `samdesired: REG_SAM_FLAGS`;
  - `RegOpenKeyExW` (line 376) — same shape, for reading and deleting;
  - `RegSetValueExW` — `(hkey: HKEY, lpvaluename: P1, reserved: Option<u32>,
    dwtype: REG_VALUE_TYPE, lpdata: Option<&[u8]>) -> WIN32_ERROR` — the `REG_SZ` writer
    for the Winlogon and Run values;
  - `RegQueryValueExW` (line 489) — the reader for `--autologon status`;
  - `RegDeleteValueW` (line 211) — the undo;
  - `RegCloseKey` — verified present;
  - `pub const HKEY_LOCAL_MACHINE: HKEY = HKEY(-2147483646i32 as _)` and
    `pub const REG_SZ: REG_VALUE_TYPE = REG_VALUE_TYPE(1u32)`; `pub struct HKEY(pub *mut
    core::ffi::c_void)`.
- The crate's `Cargo.toml`: the feature is named `Win32_System_Registry = ["Win32_System"]`.
  Adding it to `crates/shell/Cargo.toml`'s feature list is the only manifest change; the
  crate version stays `=0.62.2`, so `Cargo.lock` is untouched.
- `src\Windows\Win32\UI\Shell\mod.rs`: `pub unsafe fn IsUserAnAdmin() -> BOOL` — the
  elevation check; feature `Win32_UI_Shell` is already enabled.
- `src\Windows\Win32\Security\mod.rs`: `GetTokenInformation`, `TokenElevation`,
  `TOKEN_ELEVATION` — the backup elevation check; feature `Win32_Security` is already
  enabled.

**Microsoft's documentation** for the auto sign-in keys — KB 324737, "Configure Windows to
automate logon", `learn.microsoft.com/en-us/troubleshoot/windows-server/user-profiles-and-
logon/turn-on-automatic-logon` (fetched 2026-12-28, page updated 2026-02-19):

- The key: `HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon`.
- The values, all string (`REG_SZ`): `AutoAdminLogon` = `1`; `DefaultUserName`;
  `DefaultPassword`; `DefaultDomainName` (only for domain-joined machines, FQDN).
- If `DefaultPassword` is absent, Windows changes `AutoAdminLogon` from `1` to `0` — the
  reason the installer writes password and switch together.
- The password is stored in plain text and the key can be read remotely by the
  Authenticated Users group — the security note the owner accepted at stage 4.
- A defined Logon Banner (GPO or local policy) disables the feature; an interactive logon by
  a different user rewrites `DefaultUserName`; holding Shift at logon bypasses auto logon.
  All three are disclosed in §9.

**Code references** are line-cited where given (§1, §4, §5); they were read from the working
tree at HEAD `74f868f`.

**Not verified, and said so in the plan:**

- Inno Setup's presence on the `windows-latest` runner image — **resolved after drafting:**
  confirmed preinstalled (InnoSetup 6.7.1 and Chocolatey 2.8.0 on the windows-2025 image, per
  the actions/runner-images readme); the §6.1 `iscc /?` guard and choco fallback stay as a
  cheap no-op.
- The Run-key path (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), the Startup
  folder, and the uninstall-entry key are Windows conventions, not windows-rs APIs — they
  are not in the crate source. The Run key is exercised for real on the runner in §8.2,
  which is the verification the plan relies on.
- `IFileOpenDialog` (the file-picker fast-follow): its feature is not enabled today and it
  is not in v1; whoever builds the picker verifies it against the crate first.
- Whether `secret()` reads piped stdin on a runner (it should — `GetConsoleMode` fails on a
  pipe and the line is read regardless): §8.2's dummy-password step proves it on the first
  CI run; if it does not, the step falls back to checking the read path only.

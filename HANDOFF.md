# Glass Window: handoff

Last updated 2026-12-29, stage 5 merged on `stage-5-installer` and the owner guide drafted. This file is enough to continue the work without any other context.

## The goal

An installable, macOS-inspired "liquid glass" desktop for Windows 11 that replaces the normal Windows desktop and everything
attached to it. The owner should not be able to tell that Windows is underneath, but Windows stays the backbone so that every
Windows app still runs. It should look like their own operating system, including their own sign-in screen.

The owner has named the product: **Glass Window**. It lives in `APP` in `crates/core/src/lib.rs` and in the
`name` setting; the crate's package name stays `glass-desktop` so `Cargo.lock` is never churned.

## Hard limit: nothing touches the owner's PC

The owner said on 2026-12-28, in capitals: do not run anything on their PC, do not install anything there, do not change
anything there. Build in the cloud only. Test only on GitHub's Windows machines. The owner installs and runs the finished
program themselves, when they choose to. Do not ask to connect to the PC.

**Owner update:** the owner cannot live-test yet — stage 5 is merged with every fast-follow landed
(the guide's reconciliation pass included), and CI is working through the installer compile. When everything is done, the owner will plug the agent in with full access to the PC
for the live tests, screenshots and any fixes. Until that plug-in happens, this hard limit stays fully
in force: nothing is installed, run, or changed on the owner's machine.

## Decisions the owner made

| Question | Decision |
|---|---|
| Build on their existing shell project (a fork of another shell)? | No. Start from scratch. Do not copy code from it. |
| How is the Windows desktop replaced? | Windows Explorer keeps running but is hidden completely. It is not removed as the sign-in shell, because Store apps, Settings and many programs need it. |
| Sign-in | They want their own sign-in screen, with no Windows look at all. |
| Things that cannot be hidden | Accepted (see below). |
| Design | Approved on 2026-12-28. |
| Where the code lives | This repository. Work on branches, pull requests into `main`. |
| Sign-in approach (2026-12-29) | Auto sign-in at boot plus a full-screen glass gate (option 1). The owner accepted: the password stored for auto sign-in (set by the owner at install, stage 5), the gate being a cover over an already-unlocked session, and Ctrl+Alt+Del / Ctrl+Alt+Shift+W staying able to expose the desktop. |
| Account (2026-12-29) | Microsoft account. Its password cannot be checked by `LogonUserW`, so the gate checks a PIN or password the owner sets in Glass Window, stored as a salted hash in `%LOCALAPPDATA%\GlassWindow\`. |
| Lock (2026-12-29) | The menu's **Lock** shows the glass gate. A separate **Lock for real** item calls the Windows lock screen (`LockWorkStation`). |
| Product name | **Glass Window** — confirmed by the owner; code, docs and later the shortcuts and installer all carry it. |
| Licence | MIT — confirmed by the owner (it had been a placeholder). |
| Stage 5 install | Per-user install to `{localappdata}\Programs\GlassWindow` via Inno Setup 6; uninstall keeps `config.toml` and `gate.cred` by default, with a yes/no "remove everything" dialog when interactive (Inno 6 has no checkbox for it) and the `GLASS_REMOVECONFIG=1` environment variable when silent; the auto sign-in task is offered only on an elevated install and starts unchecked, its password typed by the owner at install time. |

The stage 4 plan is `docs/stage-4-signin-plan.md`; the stage 5 plan is `docs/stage-5-plan.md`.
**Settled:** the name (Glass Window) and the licence (MIT), plus the stage 5 install decisions in the table above.

## What no program can hide

The owner was told and accepted these:

- the logo shown before Windows loads;
- the Ctrl+Alt+Del screen;
- the "allow this app to make changes" prompts;
- Windows Update restart screens;
- what each app draws inside its own window, including its title bar and buttons.

## The design

Every surface is the same material: a live blur of whatever is behind it, a tint, a bright rim on the top edge, a soft shadow.

| Part | Where | What it does |
|---|---|---|
| Menu bar | Thin strip across the top | Logo menu on the left (Sleep, Restart, Shut Down, Lock, Sign Out, Back to Windows), then the name of the app in front. On the right: Wi-Fi, sound, battery, control panel button, date and clock. |
| Dock | Floating at the bottom, centred | Pinned and running apps with icons that grow under the pointer, a dot under running apps, a launcher button, the Bin at the end. Right-click to keep, remove or quit. |
| Desktop | Behind everything | Own wallpaper and the Desktop files, with an own right-click menu. |
| Launcher | Full screen | All apps as a grid of icons on blurred wallpaper, with search. |
| Search | Centre of the screen, Windows key | One glass field: apps, files, settings, sums, the web. |
| App switcher | Centre, Alt+Tab | A glass row of large app icons. |
| Control panel | Drops from the menu bar | Wi-Fi, Bluetooth, sound output and volume, brightness, dark and light. |
| Notifications | Top right | Glass banners in place of the Windows ones. |
| Sign-in screen | Full screen | Blurred wallpaper, picture and name, glass password field, Sleep, Restart, Shut Down. |

Safety rules, which are part of the design:

- Ctrl+Alt+Shift+W brings the Windows taskbar and desktop back at once.
- A second small process (the guard) watches the first. If the main one crashes or is killed, the guard puts the taskbar
  back and starts it again. Three quick crashes in a row and it stays off. The copy it starts again retries the
  single-instance mutex up to 20 times at 100 ms, so a race with the dying copy no longer spends the restart for
  nothing; the strike counting is unchanged.
- No system file is replaced. Nothing is injected into other programs.
- The Windows key is watched by a low-level hook on a thread of its own: a tap alone opens search, Win+L alone shows the
  Glass gate, but the key held with another one (Win+E, and the rest) stays Windows', and the hook never slows a key down.
- What the taskbar was like is written to a file *before* it is hidden.

## Build stages

| Stage | Contents | State |
|---|---|---|
| 1 | Menu bar, dock, hiding the taskbar, the way back to Windows | **Built and run on GitHub's Windows machine; smoke test passes.** Pull request 1, waiting for the owner to merge. |
| 2 | Own desktop (wallpaper, files), launcher, search, taking the Windows key | **Built and run on GitHub's Windows machine; smoke test passes.** Pull request 2, waiting for the owner to merge. |
| 3 | App switcher (Alt+Tab), control panel, notifications, volume pop-up | **Built and run on GitHub's Windows machine; smoke test passes** (run 35, commit `d567f43`). Pull request 3, waiting for the owner to merge. |
| 4 | Sign-in screen and lock | **Built and smoke-tested on GitHub's Windows machine** (run 41, commit `e75c08d`): 4a (core state machine), 4b (credential), 4c (gate window), 4d (lock integration + the hatch watch). The gate itself awaits the owner's first live test. Pull request 4, waiting for the owner to merge. |
| 5 | Settings window, installer, uninstaller, start with Windows | **Merged on `stage-5-installer`**: 5a (settings window), 5b (start with Windows + auto sign-in), 5c (Inno Setup installer), 5d (CI installer compile + bounded smoke checks), 4e (credential hardening), plus the fast-follows (guard-restart mutex retry, autostart hardening, the reviewer-fix batch, bounded smoke waits, the gate strike counter). Pull request 5 is open against `main`; CI is running on it. |
| 6 | Guide with pictures | **Drafted and reconciled**: `docs/stage-6-guide.md` — nine sections, 37 screenshot spec boxes, appendix checklist; every tag checked against the shipped code. Pictures come from the owner's PC in the access phase. |

## What exists now

A Rust workspace and an installer. One program, `glass.exe`, and `glass-setup.exe`, which CI
compiles from `installer/glass.iss` with Inno Setup 6.

```
crates/core    everything decided without asking Windows; unit-tested, runs on any system
  config.rs    settings (TOML), defaults, clamping
  desktop.rs   the desktop files: their order, and where each icon stands
  dock.rs      which apps are in the dock; icon positions and magnification; hit testing
  guard.rs     the guard's rule: when to restart after a crash
  launcher.rs  the launcher grid: where each icon stands; which apps a query keeps
  search.rs    search: how well a name matches; a safe parser for sums
  settings.rs  the settings window's rows: which fields it shows, and which edit
               applies live vs needs the program to run again
  signin.rs    the gate: its state machine (tries, cooldown), its layout, the masked field
  taskbar.rs   the note written before the taskbar is hidden
  time.rs      the menu bar clock
crates/shell   the Windows program
  main.rs      options, single instance, the guard process, crash file
  auth.rs      the Glass password: a salted PBKDF2-SHA256 hash (600 000 rounds) in
               gate.cred, written atomically, checked with a constant-time compare;
               the account name and picture for the gate
  autostart.rs start with Windows (the Run key) and auto sign-in (the Winlogon keys);
               the contracts behind --autostart and --autologon
  app.rs       the bar, the dock, the desktop, the launcher, the search field, the control
               panel, the app switcher, the notifications, and the loop that ties them together
  desktop.rs   the desktop files, the painted wallpapers, and putting the real desktop below us
  glass.rs     one piece of glass: window + shadow, live backdrop, tint, content, rim;
               and the desktop sheet: the same minus rim, shade and shadow
  gfx.rs       compositor, Direct2D surfaces, text, pictures
  search.rs    what the search field finds: sums, apps, files, settings, the web
  signin.rs    the gate window: the full-screen cover, the picture and name, the masked
               field, the power row; the marker file and the mutex that keep one gate alive
  win.rs       window classes; the window procedure only queues events; the Windows key and
               Alt+Tab hooks; the session watch; the volume watch
  apps.rs      open windows, program names, icons, activate, launch, the Start Menu's apps
  taskbar.rs   hide and restore the taskbar; reserved strips (app bars)
installer/glass.iss   the Inno Setup 6 script: per-user install, shortcuts, Run value,
                      the auto sign-in task, the uninstall order, keep-or-wipe config
installer/LICENSE.txt MIT text the wizard shows and copies; the repo root carries a copy
.github/workflows/ci.yml   format, lint, tests, release build, compile the installer
                           with iscc, upload glass-window and glass-setup, then smoke.ps1
.github/smoke.ps1          runs glass.exe on GitHub's Windows machine, takes screenshots
                           (before, desktop, search, winkey, launcher, after), checks the
                           taskbar comes back, checks the guard restarts it, and — with an
                           installer present — runs the bounded install, run and uninstall
                           checks of stage 5d
```

How it works, in short:

- Each piece of glass is its own borderless top-most window without a bitmap of its own (`WS_EX_NOREDIRECTIONBITMAP`).
  The Windows compositor (`Windows.UI.Composition`) draws into it: a shadow sprite, then a container clipped to a rounded
  rectangle holding the host backdrop brush (the blurred picture of what is behind the window), a shade and a sheen, then
  the content sprite, then a one-pixel rim. `DWMWA_USE_HOSTBACKDROPBRUSH` is what makes the live blur available.
- The desktop sheet is the same window below every other one (never top-most, never activated), with a painted gradient
  wallpaper instead of a blur: the real Windows desktop (Explorer's `Progman`/`WorkerW`) is sent below it, and sent below
  it again whenever Explorer says it restarted. Our sheet shows the files of both Desktop folders, rescanned every second.
- The launcher and the search field are glass like the menus: top-most, taking the keyboard, closed by Escape or by
  losing it. The launcher's field keeps the grid as letters are typed; the search field finds sums (a parser of its own,
  never an evaluation), Start Menu apps, files of the usual places, Settings places, and the web.
- Text and icons are painted with Direct2D into composition drawing surfaces. All drawing code works in units of 1/96 inch.
- The window procedure only writes events into a queue. The loop in `app::run` drains it after each message, so the one
  mutable `App` is never re-entered. The Windows key hook runs on a thread of its own and tells the main window by a
  registered message, which becomes an event like any other.
- The taskbar is hidden by setting it to auto-hide and hiding its windows. `%LOCALAPPDATA%\GlassWindow\taskbar.txt`
  exists exactly while it is hidden. The bar and the dock reserve their strips as ordinary app bars.
- Files: `%LOCALAPPDATA%\GlassWindow\config.toml` (settings, saved atomically: written to
  `config.toml.tmp`, then renamed over the real one), `gate.cred` (the Glass password hash, written the same atomic way),
  and the transient files `taskbar.txt`, `gate.txt`, `crash.txt`, `notify.txt`.

## The settings window (stage 5a)

`--settings` asks the running copy to open it; with no copy running it retries the ask for
about two seconds and then exits 0. The logo menu carries a Settings row too. The window
shows six rows, in this order:

| Row | Control | How a change applies |
|---|---|---|
| Name | text | live — the menu bar shows the new name at once |
| Wallpaper | text | live — a painted name (`aurora`, `dusk`, `moss`) or a picture path |
| Live glass | toggle | **restart** — it is read once, when the windows are built |
| Sign-in | toggle | live — the gate re-reads the config when it is raised |
| Sign-in picture | text | live — the gate shows the new picture |
| Start with Windows | toggle | live — the Run key is read and written on the spot |

Opening the window never writes `config.toml`. **Save** writes it atomically (to
`config.toml.tmp`, then renamed over the real one); the live rows take effect at once.
**Apply and restart** saves and then exits the program with code 3; the guard sees a code
other than 0, restores the taskbar and starts the copy again. One thing to know: a restart
inside 60 seconds of a healthy start counts as a quick crash, so three quick "Apply and
restart" clicks in a row make the guard give up for good, with the taskbar back. The dock's
pins, icon size and magnification are not rows here — right-click on the dock manages them.

## Start with Windows and auto sign-in (stage 5b)

Two mechanisms, two questions. **Start with Windows** is the HKCU Run value `GlassWindow`
(the exe path, quoted when the path has a space in it): per user, no elevation, ever.
**Auto sign-in** is Windows' own: the four Winlogon values under HKLM, exactly as KB 324737
documents them, written only from the owner's own typing at an elevated console. The
password is never an argument, never in a file, and never logged or read back.

`--autostart on|off|status` — sets or removes the Run value; `status` prints the state and
exits 0 on, 1 off. It never elevates.

`--autologon status|off|set`:

- `status` prints the state and exits 0 when set, 1 when not. It never reads the password.
- `set` refuses a non-elevated prompt with exit 1 and writes nothing. Elevated, it warns
  that auto sign-in stores the Windows password in the registry in plain text and the key
  can be read remotely by the Authenticated Users group (the KB-grade warning), notes that
  a Microsoft account's name is usually the full email address, asks for the name with the
  current Windows name as the default, then the password twice with the echo off, and
  writes `AutoAdminLogon` last.
- `off` is idempotent. Nothing configured: exit 0 saying so. Configured but not elevated:
  a warning on stderr and exit 0, the values kept. Configured and elevated: it deletes all
  four Winlogon values. An unknown word prints the usage and exits 2.

The installer offers the auto sign-in task only on an elevated install, and the task starts
unchecked. The marker that triggers the post-install console is task-gated, so a plain
install never launches it.

## The installer and the uninstaller (stage 5c)

`installer/glass.iss`, Inno Setup 6. Per-user install to `{localappdata}\Programs\GlassWindow`,
Start Menu and desktop shortcuts named "Glass Window", the Run value written quoted. The
auto sign-in task (above) is offered only when the install is elevated. `installer/README-installer.md`
documents the contract and the audit fixes.

Uninstall runs in one fixed order, before any file is deleted:

1. `glass.exe --quit` (bounded), then wait up to ~15 seconds for the process to end
   (100 probes);
2. still alive: `taskkill /F /IM glass.exe` — the guard dies with it — then a ~6-second
   confirmation wait (40 probes);
3. still alive: a loud warning, and the uninstall proceeds only with that warning;
4. `--restore` (the taskbar back);
5. `--autologon off`;
6. a probe of HKLM Winlogon for a leftover `DefaultPassword`, with a loud warning if auto
   sign-in survived a non-elevated uninstall;
7. keep-or-wipe `config.toml` and `gate.cred`: a yes/no dialog when interactive, wiped only
   with the `GLASS_REMOVECONFIG=1` environment variable when silent. Both files are **kept by default** — the owner's decision.
   The CI smoke exercises the keep path (`GLASS_UNATTENDED=1`, set by `.github\smoke.ps1`);
   the wipe switch is owner-checked in the live test.

The transient files (`taskbar.txt`, `gate.txt`, `crash.txt`, `notify.txt`, plus the
`config.toml.tmp` / `gate.cred.tmp` halves of the atomic writes, if a write died
mid-way) are always removed.

Two uninstaller gotchas were learned the hard way during the CI uninstall diagnosis, and
both are now designed around:

- **Reading `WizardSilent` inside the uninstaller's `[Code]` kills it.** The silent
  uninstall exited 1 having deleted nothing; tracing pinned the death on that one read.
  Step 7 now branches on the `GLASS_REMOVECONFIG` / `GLASS_UNATTENDED` environment
  variables instead. The only `WizardSilent` read left is in the installer's
  `CurStepChanged`, which the silent installs prove safe.
- **Inno cannot delete its own running image.** `unins000.exe` kills itself at the very
  end and retries the delete about 13 times over ~3 s (verified in the 6.7.1 source); on
  a loaded CI runner an AV or instrumentation handle can outlive that window, so the
  self-delete fails silently and leaves `unins000.exe` and the folder behind while
  everything else is already gone. No Inno directive changes this. The smoke test now
  verifies the app itself is gone, tolerates only that one residue, and force-cleans it
  with a bounded retry; the owner's live test confirms the real-world self-delete.

## The Glass password (stage 4e hardening)

Writes to `gate.cred` are atomic (temp file, then rename). A file that is there but could
not be read is now told apart from one that is absent: a corrupt file starts Setup with the
note "the stored Glass password could not be read — choose a new one". PBKDF2 rounds are
now 600 000, and a file made with the old count still verifies — its own count is stored in
the file. Escape, the hatch and the Setup recovery are unchanged.

**Critical, for the owner to know:** the CNG provider was opened without the HMAC flag, so
`derive()` never worked — the gate password path was dead on every machine until this fix.
The owner's first live test will exercise it for real.

## What is tested and what is not

| | |
|---|---|
| Unit tests (29 in core, 46 in shell) | Passes on GitHub's machines: `cargo test --workspace`. They cover the desktop order and layout, the launcher grid and filtering, the search ranking, the sum parser, the settings row model, the guard's strike rule, the gate watch's strike counter, the credential file's corrupt-versus-absent note, and the single-instance wait. |
| Whole workspace compiles for Windows | CI: `cargo clippy --workspace --all-targets` with `-Dwarnings` must stay clean. |
| Running on Windows | Stages 1–4 yes, on GitHub's Windows Server machine. The smoke test runs the bar, the dock, the desktop sheet, the launcher, the search field, the Windows key hook, the taskbar coming back, and the guard restarting it. Screenshots are in the `pictures` artifact of each successful run. |
| The installer (5d) | CI compiles `installer/glass.iss` with iscc (choco fallback), checks its exit code, and uploads a `glass-setup` artifact beside `glass-window`. `smoke.ps1` then runs a bounded installer section: silent install, the installed copy runs and quits, the Run key and shortcuts are there, auto sign-in is absent, silent uninstall keeps `config.toml` and `gate.cred`, and the runner is cleaned. It probes `AutoAdminLogon` and `DefaultPassword`. The smoke seeds `signin.enabled = false` from the very first config write: the 5b gate marker would otherwise cover the photo pass and outlive `--quit`. |
| Live glass | Not seen. GitHub's machines have no graphics card and show black for live blur, so the smoke test sets `live_glass = false`. Only the owner can look at it, on their own PC, when they choose to run it. |

![Stage 1 on GitHub's Windows machine](docs/images/stage-1-ci.png)

The repository is public because GitHub would not run Actions on it while private (a billing limit on the account).

Not yet exercised, so most likely to hide bugs:

- whether icons from `IShellItemImageFactory::GetImage` arrive with the right alpha and row order (`apps::icon`), now
  also for desktop files and Start Menu shortcuts;
- the Windows key hook: whether `SetWindowsHookExW` installs on CI, whether the tap is swallowed there, and whether the
  Start menu really stays shut. The smoke test taps it and photographs what happens;
- whether sending our sheet below Explorer's `Progman`/`WorkerW` really covers the real desktop on a machine with a
  graphics card, and whether "Show desktop" (Win+D) behaves;
- menu focus: the menu takes the keyboard with `SetForegroundWindow` and closes on `WM_ACTIVATE` inactive;
- the dock's window is wider and taller than its glass (room for growing icons), so a margin around it swallows clicks;
- Explorer showing the taskbar again; it is hidden again once a second (`taskbar::keep_hidden`);
- the Alt+Tab hook on a real machine: whether the switcher shows, and whether Alt is really released when it closes
  (the stuck-key bug that was fixed);
- the volume watch's Core Audio path: it is skipped on machines without sound hardware (including CI), so it has never
  run on a test machine, only on a developer PC.

Known shortcuts in stage 2: desktop icons cannot be dragged yet and stand in a fixed order; the wallpaper is painted
(gradient presets `aurora`, `dusk`, `moss`), a picture file comes with the settings window; the launcher keeps one icon
per name; the search looks at files a few folders deep and never more than a few thousand; the search field has no
blinking caret; only the primary screen is used; all Store apps share one dock icon because they run inside
`ApplicationFrameHost.exe`.

Known shortcuts in stage 3: the volume pop-up needs sound hardware and is skipped quietly without it; the guard's
restarts can hide a fast crash from the smoke test's process check, and make its taskbar-note timing flaky;
notifications and the volume pop-up can take focus for a moment, so worst case is a stale banner until the next click;
the switcher and control panel are exercised by hand, not by the smoke test.

Why the smoke's quit checks retry (bounded, `Wait-Quit`): the quit ask is a posted message, and on a loaded runner
it can queue behind bursts of heavy per-message work — the timer watch and the shell-notification handlers each
re-enumerate every window, query DWM, open processes and read version info, and the smoke's own process launches
trigger exactly such bursts. The note is deleted as the restore's last step, so a stalled copy looks like "still
running with the note standing" — that was run 49's failure, analyzed to load, not a bug: no deadlocks, no
cross-thread locks. The retries wait until the copy and its guard (same image name) are really gone.

Known shortcuts in stage 4 so far: the gate is its own process, raised by the menu's **Lock**, by Win+L (which the
hook swallows), by `--lock`, and by a real unlock of the Windows session; while its `gate.txt` marker stands and no
gate lives, the desktop raises it again within a second, so a killed or crashed gate comes back by itself. It does
not hide the Windows taskbar itself, and its power buttons stand at the very bottom, so on a real PC check that the
cover sits over the taskbar. The gate takes the keyboard through `SetForegroundWindow`, which Windows' foreground
lock can refuse — one click on the cover re-focuses it. Its way out is Escape (and the power buttons), and it lifts
itself too: when the desktop's host window has been gone for over five seconds — the hatch, a quit, or a guard that
gave up — the cover comes off, while a crash the guard answers in well under a second never outlasts the grace. The
gate never closes on losing focus, on purpose, and a Win tap while it is up still opens search behind the cover,
which leaves the gate alone. A gate that dies without cleaning up — a hard crash or a kill — leaves its marker
standing, and the desktop would then raise it every second forever; a strike counter now mirrors the guard's:
a raise whose gate dies within 5 seconds earns a strike, three quick deaths in a row stop the auto-raise watch
(the marker stays, so the state is inspectable and a manual `glass --gate` still works, and a healthy manual
gate re-arms the watch), while a gate that lives 60 healthy seconds or lifts cleanly resets the count. Manual
raises are never refused — only the watch consults strikes. A password check that fails for a reason other than a wrong password counts as wrong (fail
closed) and says so. Waking from sleep re-covers the session only when the wake passes through a real lock and
unlock. The account picture is looked for in the roaming `AccountPictures` folder and ProgramData's
`User Account Pictures`, newest wins.

Known shortcuts in stage 5 so far: the gate's password path was dead on every machine until
the 4e HMAC fix, so `derive()` has never run on a real machine — the owner's first live test
exercises it for real. Auto sign-in has never been through a real reboot, and CI cannot:
the interactive paths (the auto sign-in console, the yes/no remove-everything dialog) are
owner-checked only. Which `DefaultUserName` a Microsoft account accepts — the full email or
the short name — is unconfirmed; the owner must say. The settings window's rows are fixed
(dock management stays on the dock), and a quick "Apply and restart" inside 60 seconds of a
start counts as a crash to the guard. Two pre-existing gate-marker wrinkles, noted during the
strike-counter review: re-enabling sign-in after it was switched off does not rewrite the gate
marker until the next desktop start (the marker is written only at startup and when the gate
raises), and a trial (`--try`) desktop runs the same gate watch, so a stale marker left by a
full run would raise the gate there too.

## Build and run

On Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
target\release\glass.exe --try       beside the Windows taskbar, hides nothing: use this first
target\release\glass.exe             the real thing: hides the taskbar
target\release\glass.exe --quit      ends it and brings Windows back
target\release\glass.exe --restore   brings the taskbar back, whatever happened
target\release\glass.exe --search    opens the search field of the running copy
target\release\glass.exe --launcher  opens the launcher of the running copy
target\release\glass.exe --lock      shows the sign-in gate over the running copy
target\release\glass.exe --gate      raises the sign-in gate as its own window
target\release\glass.exe --settings  opens the settings window of the running copy
target\release\glass.exe --set-credential  asks for a new Glass password, typed twice
target\release\glass.exe --autostart on|off|status  start glass with Windows (status: 0 = on)
target\release\glass.exe --autologon status|off|set  auto sign-in; set needs elevation; off clears
                                                     when elevated, warns otherwise;
                                                     Microsoft account: the email is the name
```

The Windows key opens search; Win+L shows the gate. Ctrl+Alt+Shift+W also ends it. On Linux only checking is possible:

```
rustup target add x86_64-pc-windows-gnu
cargo test -p glass-core
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu
cargo fmt --all --check
```

## Next steps, in order

1. Stage 5 is merged on `stage-5-installer` — every milestone is in: 5a (settings window), 5b (start with
   Windows + auto sign-in), 5c (Inno Setup installer), 5d (CI installer compile + bounded smoke checks),
   4e (credential hardening), plus the fast-follows (the guard-restart mutex retry, the autostart
   hardening, the reviewer-fix batch, the bounded smoke waits, and the gate strike counter).
   All five pull requests are merged into `main` (merge commits e888ff1 through c3e91f5),
   after three consecutive green CI runs — 75 tests, installer compile, and the bounded
   smoke with the full install-uninstall drill.
2. Stage 6 guide: the draft is at `docs/stage-6-guide.md` — nine sections, 37 screenshot spec boxes,
   appendix checklist; the reconciliation pass is merged and every tag was checked against the
   shipped code. Runners can capture windows
   (stage 3's `pictures` artifact proves it) but have no real GPU blur, so the finished guide uses pictures
   from the owner's PC.
3. Owner-access phase, after all build work: live-test everything CI could not — the gate's password path
   (it was dead on every machine until the 4e HMAC fix; the owner's first live test exercises it for real),
   Win+L gate, Escape, the hatch, the cooldowns, live blur, auto sign-in at first boot, the installer and
   uninstaller drill, and the settings window. The owner must also confirm which `DefaultUserName` their
   Microsoft account accepts — the full email or the short name. Fix what is found, take the screenshots,
   re-run the drill.
4. ~~Merge everything at the end~~ — **DONE** (owner's go-ahead, 2026-12-29): pull request 1, then 2,
   then 3, then 4, then 5 are all merged into `main` as merge commits. Of the fast-follows the
   audits recorded, all have landed, the gate strike counter included.
5. The owner asked for clean, concise code with helpful comments, and long documentation with pictures. The
   guide uses pictures from the owner's PC, captured during the access phase.

## Licence

`Cargo.toml` says MIT, and the owner has since confirmed it — the licence is MIT. The canonical text lives at
`installer/LICENSE.txt` (the installer wizard shows it); the repo root carries the same copy, so GitHub
displays it. The copyright line still reads "Glass Window contributors" — a placeholder the owner should
confirm.

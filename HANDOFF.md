# Glass Desktop: handoff

Last updated 2026-12-28, during stage 1. This file is enough to continue the work without any other context.

## The goal

An installable, macOS-inspired "liquid glass" desktop for Windows 11 that replaces the normal Windows desktop and everything
attached to it. The owner should not be able to tell that Windows is underneath, but Windows stays the backbone so that every
Windows app still runs. It should look like their own operating system, including their own sign-in screen.

"Glass Desktop" is a working name. The owner may choose another; it lives in `APP` in `crates/core/src/lib.rs` and in the
`name` setting.

## Hard limit: nothing touches the owner's PC

The owner said on 2026-12-28, in capitals: do not run anything on their PC, do not install anything there, do not change
anything there. Build in the cloud only. Test only on GitHub's Windows machines. The owner installs and runs the finished
program themselves, when they choose to. Do not ask to connect to the PC.

## Decisions the owner made

| Question | Decision |
|---|---|
| Build on their existing shell project (a fork of another shell)? | No. Start from scratch. Do not copy code from it. |
| How is the Windows desktop replaced? | Windows Explorer keeps running but is hidden completely. It is not removed as the sign-in shell, because Store apps, Settings and many programs need it. |
| Sign-in | They want their own sign-in screen, with no Windows look at all. |
| Things that cannot be hidden | Accepted (see below). |
| Design | Approved on 2026-12-28. |
| Where the code lives | This repository. Work on branches, pull requests into `main`. |

**Still open:** how the sign-in screen works. Three options were offered and none was chosen yet:

1. *Recommended.* Windows signs in silently at start-up, then a full-screen glass screen asks for the Windows password
   before showing the desktop. It looks like their own OS but is easier to get past than the real Windows sign-in.
2. Keep the real Windows sign-in and only restyle it (wallpaper, colours). Fully secure, still recognisably Windows.
3. Own welcome screen with no password.

Ask again before building stage 4. Option 1 changes the PC's security, so it needs the owner's explicit choice.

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
  back and starts it again. Three quick crashes in a row and it stays off.
- No system file is replaced. Nothing is injected into other programs.
- What the taskbar was like is written to a file *before* it is hidden.

Not in the first version: app menus (File, Edit) in the menu bar; coloured round window buttons on other apps' windows;
changing the boot logo; replacing virtual desktops and Win+Tab; desktop widgets.

## Build stages

| Stage | Contents | State |
|---|---|---|
| 1 | Menu bar, dock, hiding the taskbar, the way back to Windows | **Code written, type-checked and linted. Never run on Windows yet.** |
| 2 | Own desktop (wallpaper, files), launcher, search, taking the Windows key | Not started |
| 3 | App switcher (Alt+Tab), control panel, notifications, volume pop-up | Not started |
| 4 | Sign-in screen and lock (needs the open decision above) | Not started |
| 5 | Settings window, installer, uninstaller, start with Windows | Not started |
| 6 | Guide with pictures | Not started |

## What exists now

A Rust workspace. One program, `glass.exe`, no installer yet.

```
crates/core    everything decided without asking Windows; unit-tested, runs on any system
  config.rs    settings (TOML), defaults, clamping
  dock.rs      which apps are in the dock; icon positions and magnification; hit testing
  guard.rs     the guard's rule: when to restart after a crash
  taskbar.rs   the note written before the taskbar is hidden
  time.rs      the menu bar clock
crates/shell   the Windows program
  main.rs      options, single instance, the guard process, crash file
  app.rs       the bar, the dock, the menus, and the loop that ties them together
  glass.rs     one piece of glass: window + shadow, live backdrop, tint, content, rim
  gfx.rs       compositor, Direct2D surfaces, text, pictures
  win.rs       window classes; the window procedure only queues events
  apps.rs      open windows, program names, icons, activate, launch
  taskbar.rs   hide and restore the taskbar; reserved strips (app bars)
.github/workflows/ci.yml   format, lint, tests, release build, then smoke.ps1
.github/smoke.ps1          runs glass.exe on GitHub's Windows machine, takes screenshots,
                           checks the taskbar comes back, checks the guard restarts it
```

How it works, in short:

- Each piece of glass is its own borderless top-most window without a bitmap of its own (`WS_EX_NOREDIRECTIONBITMAP`).
  The Windows compositor (`Windows.UI.Composition`) draws into it: a shadow sprite, then a container clipped to a rounded
  rectangle holding the host backdrop brush (the blurred picture of what is behind the window), a shade and a sheen, then
  the content sprite, then a one-pixel rim. `DWMWA_USE_HOSTBACKDROPBRUSH` is what makes the live blur available.
- Text and icons are painted with Direct2D into composition drawing surfaces. All drawing code works in units of 1/96 inch.
- The window procedure only writes events into a queue. The loop in `app::run` drains it after each message, so the one
  mutable `App` is never re-entered.
- The taskbar is hidden by setting it to auto-hide and hiding its windows. `%LOCALAPPDATA%\GlassDesktop\taskbar.txt`
  exists exactly while it is hidden. The bar and the dock reserve their strips as ordinary app bars.
- Files: `%LOCALAPPDATA%\GlassDesktop\config.toml` (settings), `taskbar.txt`, `crash.txt` (last crash).

## What is tested and what is not

| | |
|---|---|
| Core logic (8 unit tests) | Passes: `cargo test -p glass-core` |
| Whole workspace compiles for Windows | Yes: `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu` with `-Dwarnings` is clean |
| Running on Windows | **Not done.** The code was written on Linux, where it cannot be linked or run. The first CI run on the pull request is the first real test. Expect bugs. |
| Live glass | Not seen. GitHub's machines have no graphics card and show black for live blur, so the smoke test sets `live_glass = false`. Only the owner can look at it, on their own PC, when they choose to run it. |

Things most likely to need fixing on first run:

- whether icons from `IShellItemImageFactory::GetImage` arrive with the right alpha and row order (`apps::icon`);
- menu focus: the menu takes the keyboard with `SetForegroundWindow` and closes on `WM_ACTIVATE` inactive;
- the dock's window is wider and taller than its glass (room for growing icons), so a margin around it swallows clicks;
- Explorer showing the taskbar again; it is hidden again once a second (`taskbar::keep_hidden`).

Known shortcuts in stage 1: only the primary screen is used; all Store apps share one dock icon because they run inside
`ApplicationFrameHost.exe`; the Windows key still opens the Windows Start menu until stage 2 takes it; dark glass only.

## Build and run

On Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
target\release\glass.exe --try       beside the Windows taskbar, hides nothing: use this first
target\release\glass.exe             the real thing: hides the taskbar
target\release\glass.exe --quit      ends it and brings Windows back
target\release\glass.exe --restore   brings the taskbar back, whatever happened
```

Ctrl+Alt+Shift+W also ends it. On Linux only checking is possible:

```
rustup target add x86_64-pc-windows-gnu
cargo test -p glass-core
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu
cargo fmt --all --check
```

## Blocked right now

The first CI run did not start: GitHub refused it with "recent account payments have failed or your spending limit needs
to be increased" (the repository is private, so Actions minutes are billed to the owner's account). Nothing is wrong with
the code or the workflow as far as that run shows. Ways forward: fix the billing or spending limit under GitHub Settings,
Billing and plans; make the repository public (Actions are free there). Testing on the owner's PC is not allowed.

## Next steps, in order

1. Get the CI run on the stage 1 pull request green. Read the `pictures` artifact (`before`, `desktop`, `after`) and fix
   what the screenshots show.
2. The live glass cannot be checked by us (GitHub's machines have no graphics card, and the owner's PC is off limits).
   Say so plainly when handing over; the owner will see it first when they run it themselves.
3. Merge stage 1, then stage 2: an own desktop window behind everything (wallpaper, Desktop files), the launcher, search,
   and a low-level keyboard hook on its own thread so the Windows key opens search instead of Start.
4. Ask the sign-in question again before stage 4.
5. The owner asked for clean, concise code with helpful comments, and long documentation with pictures. The guide (stage 6)
   should use screenshots from the CI run.

## Licence

`Cargo.toml` says MIT. That was a placeholder choice, not the owner's decision. Ask before publishing.

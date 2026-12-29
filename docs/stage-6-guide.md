# Glass Window — the owner's guide

*Stage 6 draft. Written for the owner: plain words, no jargon, every picture specified.
This draft contains **no images** — every picture is a marked box saying exactly what to
capture; the real screenshots are taken from your PC during the access phase and drop
into these boxes. The full capture list is in section 9.*

How to read the boxes: each one looks like this —

> **📷 SNN · title** — *Screen / state / moment / size.*

The number (S01, S02, …) matches the checklist in section 9, so nothing is missed.

---

## 1. What this is — and what no program can hide

### What Glass Window is

Glass Window is a new desktop for Windows 11. When it runs, the ordinary Windows desktop —
the taskbar at the bottom, the Start menu, the plain wallpaper — is replaced by Glass
Window's own: a thin **menu bar** across the top, a floating **dock** of your apps at the
bottom, your own **wallpaper** and desktop files, a full-screen **launcher**, a **search**
field that opens when you tap the Windows key, and your own **sign-in screen** with a
glass password field.

Windows is still the backbone underneath. Every Windows program still runs exactly as
before — Explorer keeps running (Store apps, Settings and many programs need it), it is
simply hidden completely behind Glass Window. Nothing is injected into other programs and
no system file is replaced.

The whole design is one material: a live blur of whatever is behind each surface, a tint,
a bright rim on the top edge, a soft shadow. That is the "liquid glass" look — the blur is
live, so it moves with what is behind it.

### What no program can hide

You were told about these before the work started, and you accepted them. They are the
honest limits of any replacement desktop on Windows — no program, however good, can cover
them:

| What you will still see | When |
|---|---|
| The **boot logo** shown before Windows loads | Every start of the PC |
| The **Ctrl+Alt+Del screen** | Whenever you press those three keys (they are the system's, not any program's) |
| The **"allow this app to make changes" prompts** (UAC) | Whenever a program asks for administrator rights |
| **Windows Update restart screens** | When Windows updates itself and wants to restart |
| **What each app draws inside its own window** — its title bar, its buttons, its menus | Whenever an app is open |

Everything *around* those — the desktop, the taskbar, the sign-in screen, the Start menu,
the notifications — is Glass Window's.

### The safety promises

These are built into the design and survive everything else:

- **Ctrl+Alt+Shift+W** brings the Windows taskbar and desktop back at once, whatever is
  happening. It works even while the sign-in gate is up. It is your way home; section 6
  is entirely about it.
- **A guard watches the main program.** A second small process watches Glass Window. If
  the main one crashes or is killed, the guard puts the taskbar back and starts Glass
  Window again. Three quick crashes in a row and the guard gives up — and giving up means
  it leaves the taskbar visible, the safe outcome.
- **The taskbar is written down before it is hidden.** What the taskbar was like is saved
  to a file *before* Glass Window hides it, and the real taskbar is restored from that
  note when Glass Window ends. There is always a record.

> **📷 S09 · first look** — *Screen: the whole desktop. State: Glass Window running for
> the first time — menu bar at the top, dock at the bottom, own wallpaper, no Windows
> taskbar visible. Moment: right after first launch, nothing else open. Size: full screen,
> 1920×1080 (or your screen's native size).*
>
> *This is the hero shot; it may be reused at the top of the guide once the real
> screenshots exist.*

---

## 2. Installing

### Where the installer comes from

Glass Window is built automatically on GitHub. Every successful build run uploads downloadable **artifacts**:
`glass-setup` (containing the installer `glass-setup.exe`) and `glass-window`
(containing the program `glass.exe`). You get the installer from the *Artifacts* section of the
newest green run on the `stage-5-installer` branch (pull request #5), until the merge. Download `glass-setup.exe` and keep it somewhere you can find it
(Downloads is fine).

### What Windows will say first (SmartScreen)

> **📷 S01 · SmartScreen** — *Screen: the blue "Windows protected your PC" window. State:
> right after double-clicking glass-setup.exe the first time. Moment: before clicking
> anything. Size: window only, cropped tight.*

The installer is **not signed with a paid certificate**, so Windows will show its SmartScreen
warning: *"Windows protected your PC"* with a *More info* link. **This is expected.** It
appears for small programs that are not commercially signed. Click **More info**, then
**Run anyway**. That is your call to make, and it is the only time you need to.

### The wizard

> **📷 S02 · licence page** — *Screen: the installer wizard. State: the licence page
> (the MIT licence text). Moment: first wizard page. Size: wizard window, cropped.*

1. The wizard opens on the **licence page** — Glass Window is MIT-licensed, the text is
   shown in full. Accept it.
2. It asks where to install. The default is the right one and needs no thinking about:
   Glass Window installs **for your user only**, into your own
   `AppData\Local\Programs\GlassWindow` folder. No system folders, no admin needed for
   the files.
3. **The elevation choice.** Windows may offer to run the installer *elevated* (as
   administrator). Two honest options:
   - **Do not elevate** — everything still installs and works. The one thing you lose is
     the *automatic sign-in* step: the wizard does not offer it at all without elevation
     (step 6 below). You can set it up later; section 5 explains the flag and why it
     needs admin.
   - **Elevate** — needed only if you want automatic sign-in at boot set up during
     install.
4. **The warning page.** Whatever you choose, the wizard shows a short warning
   (`WARNING.txt`):

   > *Install Glass Window as the user who will run it. If Windows asks for DIFFERENT
   > administrator credentials at the elevation prompt, the program files and the "start
   > with Windows" entry go into that other user's profile — not yours. When in doubt,
   > choose the option that does NOT elevate.*

   In plain words: **log in as yourself before installing.** If the elevation prompt asks
   for someone else's password, say no — otherwise Glass Window lands in the wrong user's
   account and you will wonder why it is not yours.

> **📷 S03 · elevation dialog** — *Screen: the Windows user account control dialog asking
> for administrator credentials, shown by the installer. Moment: while the wizard runs.
> Size: dialog cropped.*
>
> **📷 S04 · the WARNING.txt page** — *Screen: the installer wizard. State: the page
> carrying the profile-mismatch warning text. Moment: during install. Size: wizard
> window, cropped.*

5. The installer copies the program, creates a **Start Menu folder "Glass Window"** with
   the app inside, and puts a **"Glass Window" shortcut on your desktop**. It also writes
   the **"start with Windows" entry** — Glass Window starts by itself whenever you sign
   in. That entry is on by default; section 5 and section 8 explain how to turn it off.
6. **The automatic sign-in step (optional, elevated installs only, unticked by
   default).** If — and only if — the install ran elevated, the wizard shows an extra
   step: a checkbox to set up automatic sign-in at boot, the feature that makes
   Windows log you in by itself so the glass gate is the first thing you see.
   **The checkbox starts out unticked** — nothing is set up unless you tick the box
   yourself; that tick is your opt-in, and it is deliberate. The checkbox carries
   the full warning, and it is worth reading once:

   > Automatic sign-in stores your Windows password **in plain text** in the registry,
   > where anything running as you — and, on a network, other machines — can read it.
   > The safer alternative is Microsoft's own free **Sysinternals Autologon** tool, which
   > stores the password encrypted. You may skip this and set it up later.

   If you tick the box, the installer opens a **console window** that asks for your
   account name — your current Windows name is offered as the default, and for a
   Microsoft account the name is usually the **full email address**, not the local
   profile name — and then your password, **twice**. Nothing you type is echoed to
   the screen (the typing is invisible — that is normal), and the password is never
   written to any file, log or command line by the installer; the installer only
   starts the program that asks. If something goes wrong (a typo, a mismatch), the
   wizard says so plainly and tells you how to retry: run
   `glass.exe --autologon set` yourself from an **elevated** terminal (section 5
   explains the flag and its siblings).

> **📷 S05 · auto sign-in task page** — *Screen: the installer wizard. State: the page
> with the "automatic sign-in" checkbox and its warning text. Moment: during install,
> elevated path. Size: wizard window, cropped.*
>
> **📷 S06 · auto sign-in console** — *Screen: the black console window the installer
> opens. State: Glass Window asking for the account name and password (echo off — nothing
> shows while typing). Moment: while you type. Size: console window, cropped.*
>
> **📷 S07 · auto sign-in failure notice** — *Screen: the installer's message box after a
> failed auto sign-in (mismatched passwords, or refused). Moment: deliberately type a
> wrong password twice to capture this one. Size: message box, cropped.*

7. Finish. Glass Window does **not** start itself immediately after install — you launch
   it from the Start Menu or the desktop shortcut when you are ready. (It *will* start
   itself at every future sign-in, because of the Run entry from step 5.)

> **📷 S08 · finished** — *Screen: the desktop after install completes. State: the "Glass
> Window" desktop shortcut visible, Start Menu folder "Glass Window" open next to it.
> Moment: right after the wizard's finish page. Size: full screen.*

---

## 3. First run

### Starting it

Double-click the **Glass Window** desktop shortcut, or find *Glass Window* in the Start
Menu. Within a second the Windows taskbar is hidden and the Glass desktop takes over —
menu bar on top, dock at the bottom, your wallpaper behind. A note about what the taskbar
was like is written to `%LOCALAPPDATA%\GlassWindow\taskbar.txt` *before* it is hidden, and
that note goes away when the taskbar comes back.

**A cautious first run.** If you would rather see Glass Window without anything hidden,
run it in *try* mode instead: from a terminal, `glass.exe --try`. It starts beside the
Windows taskbar and hides nothing. Nothing about it is different except the hiding — a
good way to learn the pieces before committing.

> **📷 S10 · try mode** — *Screen: the desktop with BOTH the Windows taskbar and the
> Glass Window menu bar and dock visible. State: `glass.exe --try` running. Moment: right
> after it starts. Size: full screen.*

### Setting your Glass password

Glass Window has its **own password**, separate from your Windows or Microsoft-account
password. That is on purpose: your account is a Microsoft account, and Windows does not
let programs check a Microsoft-account password the way a local one can be checked. So
the gate checks a password **you** choose, stored as a scrambled hash (salted
PBKDF2-SHA256 — one-way: even the program cannot read it back, it can only compare) in a
file called `gate.cred` in `%LOCALAPPDATA%\GlassWindow\`.

Two ways to set it — do one of them before you rely on the gate:

- **The friendly way:** lock the desktop (section 5) and the gate will notice there is no
  password yet and show the *create* flow itself: "Choose a Glass password", then "Type it
  again". The first right answer stores it and lifts the cover.
- **The terminal way:** run `glass.exe --set-credential`. It asks for the new password
  twice, with the echo off (nothing shows while you type — normal). Both must match and be
  non-empty, or nothing is stored.

> **📷 S11 · the create flow** — *Screen: the full-screen glass gate. State: no password
> stored yet — the hint line reads "Choose a Glass password" (then "Type it again" after
> the first typing). Moment: first lock with no credential set. Size: full screen.*

### What the gate does

The gate is a full-screen glass cover over the session: your account picture and name,
one glass password field with a blinking caret, a hint line under the field, and three
power buttons at the very bottom — **Sleep**, **Restart**, **Shut Down**.

- Type your Glass password and press **Enter**. Right → the cover lifts and the desktop is
  yours. Wrong → the hint line says so and you can try again.
- **Escape** ends the gate *without* unlocking — the session underneath stays exactly as
  it was. Escape is an exit, not a bypass.
- **Too many wrong tries.** After **5 wrong tries** the gate starts a **30-second
  cooldown**: the field stops taking typing and the hint line counts down. Each further
  wrong try **doubles** the cooldown, up to a maximum of **15 minutes**. A wrong try
  *during* a cooldown is counted but does not make the current cooldown longer. This is
  anti-guessing protection, and it cannot lock you out of your PC — the hatch (section 6)
  and the power buttons still work, and section 8 explains how to recover a forgotten
  Glass password.
- A password check that fails for a reason *other* than a wrong password counts as wrong
  and says so — the gate fails closed, never open.

> **📷 S12 · wrong password** — *Screen: the gate. State: one wrong try — the hint line
> shows the wrong-password note, the caret still blinking in the field. Moment: after
> pressing Enter with a wrong password. Size: full screen.*
>
> **📷 S13 · the cooldown** — *Screen: the gate. State: five wrong tries have started the
> 30-second cooldown — the field is dead, the hint line shows the countdown ticking.
> Moment: mid-countdown. Size: full screen.*
>
> **📷 S14 · the power row** — *Screen: the bottom of the gate. State: the three power
> buttons — Sleep, Restart, Shut Down — visible. Moment: any time the gate is up. Size:
> crop of the bottom strip, or full screen with the row clearly visible.*
>
> **📷 S15 · the moment it lifts** — *Screen: the desktop revealed. State: the gate has
> just been opened by the right password (or Escape) — the cover is gone, the Glass
> desktop is back. Moment: immediately after Enter with the right password. Size: full
> screen.*

### Checking the password from a terminal

Two small commands exist for checking, not for daily use:

- `glass.exe --credential-status` — says whether a Glass password is set at all
  (exit code 0 = set, 1 = not).
- `glass.exe --auth-check` — asks for a password and checks it against the stored one
  (exit code 0 = matches). Useful after a suspected typo.

There is deliberately **no backdoor flag** — no `--unlock` exists. The gate's only ways
through are the right password, Escape (which does not unlock), the power buttons, and
the hatch.

---

## 4. A tour of the desktop

Everything below is already there once Glass Window runs. This section walks through it
piece by piece; nothing here needs setting up first.

### The menu bar

A thin strip across the top of the screen.

- **Left:** the Glass Window mark. Click it and a menu drops down with exactly these
  rows: **Sleep**, **Restart…**, **Shut Down…**, then a gap, then **Lock**, **Lock for
  real**, **Sign Out**, **Settings…**, then a gap, then **Back to Windows**. (Section 5
  explains Lock vs Lock for real; section 6 explains Back to Windows; **Settings…**
  opens the settings window described further down this section.) Next to the mark,
  the name of the app in front.
- **Right:** Wi-Fi, sound, battery, a control panel button, and the date and clock.

> **📷 S16 · the bar** — *Screen: the menu bar, full width. State: idle desktop, an app
> open so its name shows next to the mark. Moment: any quiet moment. Size: full-width
> strip, cropped tight.*
>
> **📷 S17 · the logo menu** — *Screen: the menu dropped from the mark. State: all rows
> visible — Sleep, Restart…, Shut Down…, Lock, Lock for real, Sign Out, Settings…, Back
> to Windows. Moment: right after clicking the mark. Size: menu cropped, bar included
> for context.*

### The dock

Floating at the bottom, centred: your pinned and running apps.

- Icons **grow under the pointer** as you move across the dock.
- A small **dot** stands under every app that is running.
- At one end a **launcher** button; at the other end, the **Bin**.
- **Right-click** any icon for its menu: **Open** (or **Show**, when the app has a window
  open), then **Keep in Dock** / **Remove from Dock** depending on whether it is pinned,
  and — for apps with windows open — **Quit**.

Store apps all share one dock icon, because they run inside the same Windows host
process; that is a known limitation, not a bug.

> **📷 S18 · the dock** — *Screen: the dock. State: two or three apps running (dots
> visible), the pointer over one icon so it is grown. Moment: mid-hover. Size: dock
> strip, cropped tight.*
>
> **📷 S19 · dock right-click** — *Screen: the dock with an icon's menu open. State: rows
> Open / Keep in Dock (or Remove from Dock) / Quit visible. Moment: right after
> right-clicking a running app. Size: menu cropped.*

### The launcher

Click the launcher button in the dock (or run `glass.exe --launcher` to ask the running
copy). The whole screen fills with a grid of every app you have — Start Menu programs and
Store apps — drawn on the blurred wallpaper, with a search field at the top. As you type,
the grid keeps only the apps whose names match. **Escape** closes it; clicking away
closes it too.

One icon per name: if two programs share a name, the launcher keeps one of them.

> **📷 S20 · the launcher** — *Screen: the full-screen launcher grid. State: no query
> typed, the whole grid visible. Moment: right after opening. Size: full screen.*
>
> **📷 S21 · launcher filtered** — *Screen: the launcher with a few letters typed. State:
> the grid narrowed to matching apps, the field showing the query. Moment: mid-typing,
> e.g. "not". Size: full screen.*

### Search — the Windows key

**Tap the Windows key** (press and release it alone) and a single glass search field
opens in the centre of the screen. It finds:

- **sums** — type `12*7+5` and it answers; the arithmetic is Glass Window's own careful
  parser, never a shortcut execution;
- **apps** — everything in the Start Menu;
- **files** — from the usual places (Desktop, Documents and the like), a few folders deep;
- **settings** — places in Windows Settings;
- **the web** — anything that looks like a search rather than a name.

**Escape** closes it, as does clicking away.

The Windows key is *watched*, not taken: a **tap** alone opens search; **Win+L** alone
shows the glass gate (section 5); and the Windows key **held with another key** — Win+E,
Win+D, and the rest — stays Windows' own, exactly as before. The watch runs on a thread of
its own and never slows a key down.

> **📷 S22 · the search field** — *Screen: the search field centred on the blurred
> desktop. State: empty field, ready. Moment: right after a Windows-key tap. Size: full
> screen.*
>
> **📷 S23 · a sum answered** — *Screen: the search field with results. State: a sum like
> `12*7+5` typed, the answer shown. Moment: after typing. Size: field and results
> cropped.*

### The app switcher

**Hold Alt and tap Tab** — Glass Window's own app switcher rises in the centre: a glass
row of large icons for the open apps, in the macOS spirit. Keep holding Alt and keep
tapping Tab to walk the row; release to land on an app. (The Windows version of this
exists too; Glass Window's hook shows its own instead.)

> **📷 S24 · the switcher** — *Screen: the app switcher row, centred. State: two or three
> apps open, the switcher up. Moment: Alt held, Tab tapped. Size: full screen (the row is
> centred).*

### The control panel

The button at the right of the menu bar drops the **control panel**: Wi-Fi, Bluetooth,
sound output and volume, brightness, and dark/light switching — all in one glass panel.
(The volume *pop-up* is separate: changing the volume with the keyboard shows a small
glass pop-up. It needs sound hardware; on a machine without any it is quietly skipped.)

> **📷 S25 · the control panel** — *Screen: the control panel dropped from the menu bar.
> State: all controls visible. Moment: right after clicking the bar's control button.
> Size: panel cropped, bar included.*
>
> **📷 S26 · notifications** — *Screen: the top-right corner. State: one or two glass
> notification banners in place of the Windows ones. Moment: right after a notification
> arrives. Size: corner crop.*
>
> **📷 S27 · the volume pop-up** — *Screen: the volume pop-up. State: mid-change, the
> slider visible. Moment: right after pressing a volume key. Size: pop-up cropped.*
>
> *Notifications and the volume pop-up can take focus for a moment; the worst case is a
> stale banner until the next click — known, cosmetic.*

### The settings window

The settings window edits your saved settings. It is raised from the logo menu (the
**Settings…** row) or from a terminal with `glass.exe --settings` — which asks the
running copy to open the window. If no copy is running, the command looks for one for
about two seconds and then exits quietly (exit 0, no window): start Glass Window
first, then ask.

The window is a glass panel in the middle of the screen, titled **Settings**, with
six rows, a note line under them, and two buttons at the bottom: **Save** on the
left and **Apply and restart** on the right. The rows edit a **draft** — a copy of
your config — and **merely opening the window never writes `config.toml`**: nothing
is saved until you press **Enter** or **Save** (or **Apply and restart**).
**Escape** or clicking away closes the window and drops the draft unsaved.

The six rows, in the order the window shows them:

| Row | What it edits | Applies… |
|---|---|---|
| **Name** | The name of your system — the menu bar carries it when no app is in front | **live** — the bar shows the new name on its next look |
| **Wallpaper** | A painted name — `aurora`, `dusk`, `moss` — or the path of a picture | **live** — the desktop repaints the wallpaper as soon as you save |
| **Live glass** | Blur what is behind the glass; off paints plain panels | **needs a restart** — it is read once, when the windows are built |
| **Sign-in** | Whether the sign-in gate stands at boot and on Lock | **live** — the gate re-reads the config each time it is raised, so the next gate sees it |
| **Sign-in picture** | The path of a picture, or empty for a painted circle | **live**, same as above |
| **Start with Windows** | Whether Glass Window starts when you sign in | **live — and no field of the config at all** (see below) |

One plain word about the **Wallpaper** row: the painter only paints those three
gradients. A path of your own picture is stored in the settings, but the desktop
paints the fallback (`aurora`) until a picture-wallpaper painter lands — the name
or path is remembered, and the painting comes with the painter.

The **Start with Windows** row is the odd one out, deliberately: its state lives in
the Run entry the installer writes, not in `config.toml`. Flipping the switch writes
the Run value at once — through the same code as `glass.exe --autostart` (section 5)
— with no restart, and it is never saved to the config file and never part of the
draft. That means it takes effect the moment you flip it: **Escape and clicking away
do not undo it.** If the write ever fails, the note line says so and the window
stays up; nothing is lost.

The note line under the rows tells you what the row the keyboard stands on takes;
while a **Live glass** change stands, it says "Live glass needs a restart to take
effect" instead.

**How the window takes input.** It takes the keyboard when raised, like the launcher:
**Tab** and **↓** move down, **Shift+Tab** and **↑** move up, wrapping at the ends;
typing edits the focused text row and **Backspace** erases; **Space** flips the
switch on a toggle row; **Enter saves** and closes. Clicking a row selects it, and
clicking a toggle row flips it too; clicking another window puts the settings away.

**Save** writes `config.toml` whole — first to a temporary file beside it, then
renamed over the old one in one step — so the gate, which re-reads the config when
it is raised, never sees half a file.

**Apply and restart** is worth understanding before you press it. It saves, then ends
the program on purpose with a dedicated exit code (3). A crash ends non-zero as
well — 101 for a panic, 1 for an error return — so the guard cannot tell a settings
restart apart from one; it restarts the program on *any* code but 0, and it does not
treat a settings restart kindly forever:
a run that ends inside 60 seconds of healthy uptime counts toward the quick-crash
count, and **three quick ends in a row make the guard give up for good** — the
taskbar comes back and Glass Window stays off until you launch it yourself from the
Start Menu or the desktop shortcut (section 6 explains the count). So press it when
you mean it; three fast presses in a row land you on the ordinary Windows desktop,
not a restarted Glass Window. If you would rather not use the button, the safe
manual path for a restart-needing change is `glass.exe --quit` and then relaunching
from the Start Menu.

> **📷 S28 · the settings window** — *Screen: the settings window, centred on the
> blurred desktop. State: all six rows visible — Name, Wallpaper, Live glass, Sign-in,
> Sign-in picture, Start with Windows — with the note line and the Save / Apply and
> restart buttons. Moment: right after opening. Size: window cropped.*
>
> **📷 S29 · a live change** — *Screen: the desktop. State: the wallpaper field changed to
> a different preset and saved — the desktop shows the new wallpaper without any restart.
> Moment: right after Enter. Size: full screen.*
>
> **📷 S30 · the presets** — *Screen: the desktop twice. State: wallpaper `dusk`, then
> wallpaper `moss` (`aurora` is already covered by S09). Moment: after each save. Size:
> two full-screen shots.*

### The desktop itself

Your real desktop files — the ones in your Windows Desktop folder — are shown on Glass
Window's own sheet, rescanned every second, in Glass Window's own order and layout.
Right-click the desktop for its own menu. Dragging icons into place is not built yet —
the icons stand in a fixed order (a known stage-2 shortcut).

> **📷 S31 · desktop right-click** — *Screen: the desktop with its right-click menu open.
> State: the menu's rows visible. Moment: right after right-clicking empty desktop. Size:
> menu cropped.*

---

## 5. Locking and signing in

There are two different "locks", and the menu keeps them apart on purpose:

| Menu row | What it does |
|---|---|
| **Lock** | Shows the **glass gate** — Glass Window's own cover over the session |
| **Lock for real** | Calls the **Windows lock screen** (`LockWorkStation`) — the plain Windows one |

**Win+L** also shows the glass gate: the Windows-key watch swallows Win+L for this one
combination and raises the gate instead. (Win+L was Windows' own before; this was decided
and recorded so the key does what you expect in a Glass Window desktop.)

### After a real unlock

If you used **Lock for real** and came back through the *real* Windows unlock, the gate
re-covers the session afterwards — the session watch sees the lock and the unlock and
raises the gate again. Waking from sleep re-covers the session the same way, but **only**
when the wake passes through a real lock and unlock; a plain resume does not raise the
gate.

> **📷 S33 · the gate after a real unlock** — *Screen: the glass gate. State: raised by
> the session watch after Lock for real → Windows unlock. Moment: the instant the cover
> comes back. Size: full screen.*

### Auto sign-in at boot — how it works

Auto sign-in is never set up unless you asked for it: the installer offers the step
only on an elevated install, and its checkbox starts out unticked (section 2,
step 6); the terminal flag refuses to write anything without admin (below). With
it set up, a boot looks like this:

1. The PC starts; Windows loads. No password prompt — Windows logs you in by itself,
   using the four values the installer wrote under
   `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon` (`AutoAdminLogon`,
   `DefaultUserName`, `DefaultPassword`, `DefaultDomainName` — exactly as Microsoft
   documents them).
2. As you are logged in, the **"start with Windows" Run entry** starts `glass.exe`.
3. Glass Window hides the taskbar and raises the **gate** over the already-unlocked
   session — the first thing you see is your own sign-in screen, not Windows'.

Be clear about what this is: the gate is a **cover over an unlocked session**. Windows is
already signed in underneath; the gate stands in front. That is the trade you accepted at
stage 4, and it is why Ctrl+Alt+Del and Ctrl+Alt+Shift+W can still expose the desktop —
they reach the Windows underneath.

> **📷 S32 · boot into the gate** — *Screen: the monitor at boot. State: Windows has
> signed in by itself and the glass gate has just covered the session — picture, name,
> field. Moment: the first seconds after login, before any typing. Size: full screen.
> (Two frames welcome: the bare moment Windows lands, and the gate up.)*

### The plaintext-password warning — read this once

Automatic sign-in stores your Windows password **in plain text** in the registry. Microsoft
documents this itself: the value can be read by anything running as you, and — on a
network — remotely by the Authenticated Users group. This is not a Glass Window quirk; it
is how Windows' own automatic-logon feature works, and you accepted it at stage 4 after
being told.

**The safer alternative:** Microsoft's free **Sysinternals Autologon** tool stores the
password encrypted (in the LSA secret) instead of in plain text. If the plain-text storage
troubles you, set auto sign-in up with Autologon instead and leave Glass Window's
`--autologon` alone — the gate and the Run entry work exactly the same either way.

### The two flags from a terminal

Both switches ship as flags — both are in the `--help` list, and both print what
they did.

**`glass.exe --autostart on|off|status`** — the "start with Windows" Run entry
(section 2, step 5). It lives under your own user, so it never needs admin:

- `on` and `off` write or remove the entry, then print "start with Windows is
  on/off." and exit 0 (a failure to write the Run key says so and exits 1).
- `status` prints `on` or `off` and exits **0 when on, 1 when off** — the same
  trick as `--credential-status`, so a script can ask without parsing words.

**`glass.exe --autologon status|off|set`** — the Winlogon values above. Reading
needs no admin; setting and clearing do:

- `status` prints "auto sign-in is off." or "auto sign-in is on for …" and exits
  **0 when on, 1 when off**. It never reads, carries, or prints the password.
- `set` needs an **elevated** prompt. Not elevated: it says so, exits **1**, and
  has written nothing. Elevated: it prints the plain-text warning — and the
  Microsoft-account note (the name is usually the **full email address**, not the
  local profile name) and the Sysinternals Autologon alternative — then asks for
  the account name (your current name is the default) and the password twice,
  echo off, and writes the four values **switch last**, so a failure half-way
  leaves auto sign-in off. Mismatched or empty passwords: nothing is set, exit 1.
- `off` is gentle and idempotent — it is built so the uninstaller can call it
  without failing the uninstall: auto sign-in was never set → "nothing to
  remove," exit 0, nothing written; set but the prompt is not elevated → a
  warning on stderr telling you to re-run elevated, exit 0, nothing changed; set
  and elevated → the four values are deleted, exit 0 (a delete that itself fails
  says so and exits 1). It never half-clears.

Any other word after either flag — including the wrong case (`ON`) or a word that
belongs to the other flag — prints the usage line and exits **2**.

Uninstalling clears the auto sign-in values too — when it ran elevated; a
non-elevated uninstall warns loudly instead (section 7).

Three known wrinkles, all from Microsoft's own documentation, all harmless:

- If `DefaultPassword` is ever missing, Windows flips `AutoAdminLogon` back to `0` — auto
  sign-in simply stops, and you sign in as usual. Glass Window still starts (the Run
  entry does not depend on it), so the desktop is never left uncovered by choice.
- An interactive logon by a *different* user can rewrite `DefaultUserName`. Fix: re-run
  `glass.exe --autologon set` from an elevated prompt.
- A machine policy that defines a logon banner disables automatic logon. Nothing to do —
  sign in as usual.

---

## 6. The way back

**Ctrl+Alt+Shift+W** is your way home, and it works from anywhere: the desktop, the
launcher, the gate, mid-crash. Press it and:

- Glass Window ends;
- the **Windows taskbar and desktop come back**, exactly as they were written down before
  being hidden;
- the note file (`taskbar.txt`) is removed.

The hotkey is registered on Glass Window's main window the moment it starts, whatever
started it — the Run entry, a manual launch, or a guard restart — so the hatch survives
everything. It is registered with Windows itself, not with Glass Window's own code, which
is why it works even when Glass Window has crashed.

> **📷 S34 · the hatch moment** — *Screen: the desktop. State: the instant after
> Ctrl+Alt+Shift+W — the Windows taskbar visible again, Glass Window gone. Moment: press
> the three-key combo while Glass Window is up, capture immediately. Size: full screen.*

### What the guard does

A second small process — the **guard** — watches the main one. Its whole job:

- If Glass Window **crashes or is killed**, the guard puts the taskbar back and starts
  Glass Window again, with the count of quick crashes so far.
- A start that survives **60 seconds** counts as healthy and clears the count.
- **Three quick crashes in a row** and the guard gives up — and giving up leaves the
  taskbar visible. The safe outcome is always the visible desktop, never a hidden one.

So a crash is never a dead end: at worst you lose a minute of glass and get your Windows
taskbar back, and the guard's own note tells you what happened (`crash.txt` in
`%LOCALAPPDATA%\GlassWindow\` holds the last crash).

### Bringing the taskbar back by hand

If ever the taskbar is missing and the hatch does not answer (it should — but):

- `glass.exe --restore` — brings the Windows taskbar back, whatever happened, using the
  note that was written before the hiding;
- `glass.exe --quit` — ends the running copy and brings Windows back.

These two are the manual version of the hatch and of the guard's give-up. Neither needs
admin, neither touches anything but the taskbar and the note.

---

## 7. Uninstalling

Start it from Windows' own *Apps & features* (or *Control Panel → Programs and Features*)
— look for **Glass Window**. Note: if the install ran *without* elevation the entry lives
under your user (HKCU); if it ran elevated, under the whole machine (HKLM). Either way it
is in the list.

### What runs first — in this order

The uninstaller is careful about one thing above all: **the taskbar comes back before any
file is touched.** The whole sequence runs *before* deletion, in one place:

1. `glass.exe --quit` — Glass Window's own polite ask to end, with the running copy
   waiting for it (bounded — a wedged copy cannot hang the uninstall).
2. The uninstaller then **waits for the process to actually exit** (up to 15 seconds).
3. Still alive? `taskkill /F /IM glass.exe` — forced. Matching by image name means the
   **guard dies with the main process**, so nothing restarts Glass Window mid-uninstall.
   Then a short confirmation wait.
4. Still alive after the force? The uninstaller **says so loudly** — a message box telling
   you to end any glass processes and run the uninstaller again. It never deletes silently
   over a process it could not close.
5. `glass.exe --restore` — the taskbar back, whatever happened in steps 1–4.
6. `glass.exe --autologon off` — the four auto sign-in values cleared, **when the
   uninstaller can reach them**. This step never fails the uninstall: auto sign-in
   was never set → "nothing to remove," exit 0, and that is not an error; set but
   the uninstall ran without elevation → the flag warns on stderr and changes
   nothing, exit 0. The uninstaller then **probes the Winlogon key for a leftover
   `DefaultPassword`** — and if one is still standing, auto sign-in could not be
   cleared, and it **says so loudly**: a message box telling you auto sign-in is
   still configured and how to clear it — re-run the uninstall elevated, or run
   `glass.exe --autologon off` from an admin prompt. Only an elevated uninstall
   can clear the machine-wide keys.
7. **The keep-or-wipe question** (below), then the transient files.

### What is kept, and what is removed

**Kept by default** — your two files of value, in `%LOCALAPPDATA%\GlassWindow\`:

- `config.toml` — your settings;
- `gate.cred` — your Glass password.

The reason is simple: deleting them on uninstall would silently reset everything, and
could lock you out of your own gate on a reinstall. Delete Glass Window and install it
again next month, and your settings and your password are exactly where you left them.

**Removed always:**

- the program folder (`%LOCALAPPDATA%\Programs\GlassWindow`, including `glass.exe` and
  the licence copy);
- the Start Menu folder and the desktop shortcut;
- the "start with Windows" Run value and the uninstall entry itself;
- the four auto sign-in values — **on an elevated uninstall**, which alone can
  reach the machine-wide keys; a non-elevated uninstall leaves them standing and
  warns loudly instead (step 6);
- the transient runtime files — `taskbar.txt`, `gate.txt`, `crash.txt`, `notify.txt`, and
  the `config.toml.tmp` / `gate.cred.tmp` halves of the atomic writes —
  because they are runtime state, not settings, and a stale `gate.txt` would make a
  reinstall raise the gate forever.

### The "remove everything" option

When the uninstaller reaches step 7 it asks - but only when `config.toml` or `gate.cred`
is actually there, so a fresh uninstall shows no question: **Also remove your Glass
Window settings and Glass password?** Answer *No* to keep (the default behaviour — `config.toml` and `gate.cred`
stay, so a reinstall finds everything as you left it); *Yes* to wipe `config.toml` and
`gate.cred` as well. (In version 1 this is a yes/no question at uninstall time rather
than a checkbox in the wizard — Inno Setup cannot add a checkbox to its standard
confirmation; the choice is the same.) If you uninstall from a script silently, the switch
for wiping is the `GLASS_REMOVECONFIG=1` environment variable.

If a `GlassWindow` folder is still there after the wizard finishes and its only content
is `unins000.exe`, that is a known race between the uninstaller and antivirus software
on busy machines - it is safe to delete the folder; just mention it.

> **📷 S35 · the uninstall wizard** — *Screen: the uninstaller wizard. State: the first
> page, with the Glass Window name and the uninstall/modify choice. Moment: right after
> starting it. Size: wizard window, cropped.*
>
> **📷 S36 · the keep-or-wipe question** — *Screen: the message box asking whether to
> keep settings and the Glass password or remove everything. Moment: during uninstall, at
> the keep-or-wipe step. Size: message box, cropped.*
>
> **📷 S37 · after uninstall** — *Screen: the Windows desktop. State: the ordinary
> Windows desktop and taskbar, no Glass Window anywhere, shortcuts gone. Moment: right
> after the uninstaller finishes. Size: full screen.*

---

## 8. Troubleshooting and FAQ

### "I am locked out" — the safety net

Take this in order; every step works, and none of them needs the password you have
forgotten:

1. **Escape** ends the gate without unlocking. The session underneath is untouched — you
   are still logged in, the gate is just gone. (Escape is an exit, never a bypass.)
2. **The power buttons** on the gate — Sleep, Restart, Shut Down — work regardless of the
   password. A restart brings you back to the gate; that is fine, it is the design.
3. **The hatch: Ctrl+Alt+Shift+W.** Ends Glass Window, brings the Windows taskbar and
   desktop back. You are into ordinary Windows; from there you can do anything, including
   reinstalling or uninstalling Glass Window.
4. **Setup recovery — a forgotten Glass password.** The gate has no "forgot" button and
   there is deliberately no backdoor flag. The recovery is the file itself: with Glass
   Window *not* running, delete `%LOCALAPPDATA%\GlassWindow\gate.cred`. The next gate
   sees no credential and returns to the **create flow** — "Choose a Glass password" —
   and you set a new one. (Or, while signed in, simply run `glass.exe
   --set-credential` and type the new one twice.) Your Windows password is never involved
   in any of this.
5. **The guard's give-up** is the last net: three quick crashes leave the taskbar visible.
   A hidden desktop with a dead program always resolves to the visible Windows desktop —
   that is the rule the whole design bends around.

### The gate will not close

- **It never closes on losing focus — on purpose.** Clicking another window does not lift
  the cover; that would defeat the point. The gate lifts on the right password, on
  Escape, on the power buttons, or on the hatch.
- **The field will not take typing?** Two normal reasons: a cooldown is running (the hint
  line counts it down — wait it out, it is at most 15 minutes), or Windows' foreground
  lock refused the gate's grab for the keyboard. **One click anywhere on the cover
  re-focuses it.**
- **A Windows-key tap while the gate is up opens search *behind* the cover.** Known stage-4
  shortcut: the search field comes up under the cover and the gate is left alone. Ignore
  it or press Escape twice; the gate is unaffected.

### A dead or missing desktop

- **Screen black / nothing at all:** press **Ctrl+Alt+Shift+W**. If the taskbar is still
  missing, run `glass.exe --restore`. If Glass Window is not running at all and the
  taskbar is still missing, the note file is the record — `--restore` reads it and puts
  the taskbar back the way it was.
- **The taskbar keeps flickering back and forth:** something is fighting the hiding (an
  Explorer restart, most likely). Glass Window re-hides once a second by design; if it is
  truly endless, the hatch ends it.

### Crash loops

If Glass Window keeps dying: `crash.txt` in `%LOCALAPPDATA%\GlassWindow\` holds the last
crash — worth a look before asking for help. The guard restarts it up to three quick
crashes (a start under 60 seconds counts as quick) and then gives up, taskbar visible.
To start clean: `glass.exe --quit`, then relaunch from the Start Menu. If it crashes on
every start, the hatch and `--restore` keep you usable while the problem is looked at.

### Stale markers

Two small files can outlive a crash and confuse a restart:

- **`gate.txt`** stands while the gate is up. A gate that *dies* without cleaning up — a
  hard crash or a kill — leaves it standing, and the desktop would raise the gate every
  second forever; after three such quick deaths in a row the desktop's watch gives up and
  stops raising, mirroring the guard's strike rule. The marker stays, so the state is
  inspectable and a manual gate still works: the hatch (section 6) ends the desktop and the
  marker with it, `glass.exe --gate` raises the gate by hand (a healthy one re-arms the
  watch), or delete the file with Glass Window not running.
- **`taskbar.txt`** stands exactly while the taskbar is hidden. If it is standing and no
  Glass Window is running, `glass.exe --restore` clears it and puts the taskbar back.

### FAQ

**Why won't my Windows password open the gate?**
The gate checks your *Glass* password, set with `--set-credential` or in the gate's
create flow. It is stored as a one-way hash and is separate from your Windows or
Microsoft-account password — deliberately (section 3).

**Does the gate hide the Windows taskbar itself?**
No. The gate is a cover over the session; on the test machines it stands over everything,
but on a real PC the power row sits at the very bottom — the access phase checks that the
cover truly sits over the taskbar. If it ever does not, the hatch is still there.

**Why is only one screen covered?**
Only the primary screen is used, for now — a known stage-2 shortcut.

**Can I drag the desktop icons?**
Not yet — they stand in a fixed order. Known stage-2 shortcut.

**Why do all my Store apps share one dock icon?**
They run inside the same Windows host process, so there is one icon to show. Known
limitation.

**How do I stop Glass Window starting at login?**
Flip the **Start with Windows** switch in the settings window (section 4) — it takes
effect the moment you flip it — or run `glass.exe --autostart off` from a terminal.
Both need no admin. `--autostart status` tells you whether the entry is on (exit 0 =
on, 1 = off). Uninstalling removes the entry either way.

**I pressed "Apply and restart" in the settings window and landed on the ordinary
Windows desktop. What happened?**
The guard restarts Glass Window on any exit code but 0, and it does not tell a
settings restart apart from a crash: presses that come inside 60 seconds of healthy
uptime add to the quick-crash count, and three quick ends in a row make the guard
give up for good — the taskbar comes back and Glass Window stays off until you
launch it yourself from the Start Menu or the desktop shortcut (section 6 explains
the count; a fresh launch starts it again from zero).

**How do I see what version I have?**
`glass.exe --version` prints the name and version.

**What is the full list of commands?**
`glass.exe --help` — the program prints its own list: `(nothing)`, `--try`, `--quit`,
`--restore`, `--search`, `--launcher`, `--controls`, `--settings`, `--gate`, `--lock`,
`--notify`, `--set-credential`, `--credential-status`, `--auth-check`,
`--autostart on|off|status`, `--autologon status|off|set`, `--version`.

**Where does everything live?**
`%LOCALAPPDATA%\GlassWindow\` — `config.toml` (settings), `gate.cred` (the Glass password
hash), `taskbar.txt` (the taskbar note, while hidden), `gate.txt` (the gate marker, while
up), `crash.txt` (the last crash), `notify.txt` (a notification handed over). The program
itself is in `%LOCALAPPDATA%\Programs\GlassWindow\`.

---

## 9. Appendix — the screenshot checklist

Every placeholder in this guide has an entry here, so the access phase can capture all of
them in one pass. **Default size: full screen at the PC's native resolution**, unless the
entry says *crop*. Capture order suggestion: do the install-phase shots (S01–S08) first,
during the install itself; then the first-run and gate shots (S09–S15); then the tour
(S16–S31) in one sitting; then the boot/lock shots (S32–S33) around one real reboot; then
the hatch (S34) and the uninstall pass (S35–S37) last, since uninstalling ends the run —
reinstall afterwards if you want the machine left with Glass Window in place.

| # | Section | Screen | State to capture | Moment | Size |
|---|---|---|---|---|---|
| S01 | 2 | SmartScreen | "Windows protected your PC", *More info* link visible, before clicking anything | First double-click of `glass-setup.exe` | Crop |
| S02 | 2 | Installer wizard | Licence page (MIT text) | First wizard page | Crop |
| S03 | 2 | UAC dialog | Elevation prompt raised by the installer | During install, elevated path | Crop |
| S04 | 2 | Installer wizard | The `WARNING.txt` profile-mismatch page | During install | Crop |
| S05 | 2 | Installer wizard | Auto sign-in checkbox page with its plaintext-password warning | During install, elevated path | Crop |
| S06 | 2 | Console | `glass.exe --autologon set` asking name + password, echo off (nothing shows while typing) | While typing at the install-time console | Crop |
| S07 | 2 | Message box | Auto sign-in failure notice | Deliberately mistype the password twice | Crop |
| S08 | 2 | Desktop | "Glass Window" desktop shortcut + Start Menu folder open | Right after wizard finish | Full |
| S09 | 1 | Desktop | Glass Window first run: bar, dock, wallpaper, no taskbar (the hero shot) | Right after first launch | Full |
| S10 | 3 | Desktop | `--try` mode: BOTH Windows taskbar and Glass bar/dock visible | Right after `glass.exe --try` | Full |
| S11 | 3 | Gate | Create flow: no credential stored, hint "Choose a Glass password" | First lock with no `gate.cred` | Full |
| S12 | 3 | Gate | One wrong try: wrong-password hint, caret blinking | After Enter with a wrong password | Full |
| S13 | 3 | Gate | 30-second cooldown: field dead, countdown ticking | Mid-countdown after 5 wrong tries | Full |
| S14 | 3 | Gate | Power row: Sleep, Restart, Shut Down | Any time the gate is up | Crop (bottom strip) |
| S15 | 3 | Desktop | Gate just lifted by the right password | Immediately after correct Enter | Full |
| S16 | 4 | Menu bar | Idle bar, full width, app name shown | Quiet moment | Crop (strip) |
| S17 | 4 | Logo menu | All rows: Sleep, Restart…, Shut Down…, Lock, Lock for real, Sign Out, Settings…, Back to Windows | Right after clicking the mark | Crop |
| S18 | 4 | Dock | Running-app dots + one icon grown under the pointer | Mid-hover | Crop (strip) |
| S19 | 4 | Dock menu | Open / Keep in Dock (or Remove) / Quit rows | Right after right-click on a running app | Crop |
| S20 | 4 | Launcher | Full grid, no query | Right after opening | Full |
| S21 | 4 | Launcher | Grid filtered by a typed query | Mid-typing | Full |
| S22 | 4 | Search | Empty field, centred | Right after a Windows-key tap | Full |
| S23 | 4 | Search | A sum answered (e.g. `12*7+5`) | After typing | Crop |
| S24 | 4 | Switcher | Alt+Tab row with 2–3 apps | Alt held, Tab tapped | Full |
| S25 | 4 | Control panel | Dropped from the bar, all controls | Right after clicking the bar button | Crop |
| S26 | 4 | Notifications | Glass banners top right | Right after a notification arrives | Crop |
| S27 | 4 | Volume pop-up | Slider visible mid-change | Right after a volume key | Crop |
| S28 | 4 | Settings window | All six rows — Name, Wallpaper, Live glass, Sign-in, Sign-in picture, Start with Windows — note line, Save / Apply and restart buttons | Right after opening | Crop |
| S29 | 4 | Desktop | New wallpaper applied live, no restart | Right after saving a wallpaper change | Full |
| S30 | 4 | Desktop | Wallpaper `dusk`, then `moss` (two shots; `aurora` = S09) | After each save | 2 × Full |
| S31 | 4 | Desktop | Right-click menu open on empty desktop | Right after right-click | Crop |
| S32 | 5 | Gate at boot | Auto sign-in: Windows logged in by itself, gate covering the session | First seconds after login at a real reboot | Full |
| S33 | 5 | Gate | Raised by the session watch after Lock for real → real unlock | The instant the cover returns | Full |
| S34 | 6 | Desktop | The hatch moment: Windows taskbar back, Glass gone | Immediately after Ctrl+Alt+Shift+W | Full |
| S35 | 7 | Uninstall wizard | First page, Glass Window entry | Right after starting uninstall | Crop |
| S36 | 7 | Message box | The keep-or-wipe ("remove everything") question - only appears when `config.toml` or `gate.cred` exists | At the keep-or-wipe step | Crop |
| S37 | 7 | Desktop | Ordinary Windows desktop, taskbar, no Glass anywhere | Right after uninstall finishes | Full |

**Count: 37 placeholders (S01–S37), 38 images** (S30 is two shots).

### Reconciliation notes for integration *[not owner-facing — delete before publishing]*

- **[TBC:5a] — resolved against the shipped 5a** (`crates/core/src/settings.rs`,
  `crates/shell/src/app.rs`, and the `--settings` line of `main.rs` HELP): the window
  ships with **six** rows — the plan's five fields plus the **Start with Windows**
  toggle — titled "Settings", with a note line and the **Save** / **Apply and restart**
  buttons; the logo menu is now eight rows with **Settings…** between Sign Out and
  Back to Windows (S17 spec updated to match); Enter saves, Escape and clicking away
  close without saving, Space flips a toggle, Tab/arrows move with wrap; opening the
  window never writes `config.toml` — saves go through `write_whole` (temp file +
  atomic rename). Three deliberate 5a behaviours are documented as shipped, not
  smoothed over: the **Start with Windows** row writes the HKCU Run value live through
  the 5b autostart API (never part of the config draft, failure shows in the note
  line, window stays up); **Apply and restart** saves then exits with the dedicated
  code 3, and the guard counts that like any quick end — three inside the 60-second
  healthy window and it gives up for good, taskbar back (tour + FAQ); and the
  **Wallpaper** row stores a name or path while the painter only paints the three
  `WALLPAPERS` gradients, a path painting the fallback until a picture-wallpaper
  painter lands. `--settings` is in HELP; with no copy running it retries ~2 s and
  exits 0. S28 spec updated to the shipped layout.
- **[TBC:5b] — resolved against the shipped 5b** (`crates/shell/src/main.rs` HELP +
  CLI dispatch and `crates/shell/src/autostart.rs`): `--autostart on|off|status` and
  `--autologon status|off|set` are in `HELP`, and the guide now documents the real
  behaviour — `status` exits 0 when on / 1 when off (password never read or printed);
  an unknown word, wrong case, or a word from the other flag prints usage and exits 2;
  `set` refuses non-elevated with exit 1 and writes nothing; `off` is idempotent —
  nothing configured exits 0, configured-but-not-elevated warns on stderr and still
  exits 0, configured-and-elevated clears the four values. The Start with Windows
  toggle row did **not** ship with 5b: it belongs to the settings window, and shipped
  with 5a (see the 5a note above); `--autostart` remains the terminal way in. The
  console wording (S06) matches `set_autologon` in `main.rs`: the plain-text +
  Authenticated Users warning, the Microsoft-account email note, the Sysinternals
  alternative, the account-name default, and the password typed twice with echo off.
- **Installer facts updated from the main-tree installer rework (owner instruction,
  stage 6):** the auto sign-in task is offered **only on an elevated install** and is
  **unchecked by default** — the owner opts in via the wizard checkbox (section 2,
  step 6); and the uninstaller now **probes HKLM Winlogon for a leftover
  `DefaultPassword`** and shows a loud warning when a non-elevated uninstall could
  not clear auto sign-in (section 7, step 6). Sections 2, 5 and 7 describe this;
  nothing else about the installer was added beyond what the guide already had.
- **Contradictions found while drafting** (resolved in the guide as marked):
  1. `docs/stage-4-signin-plan.md` §6.3 says "Escape does nothing — there is no
     dismissal"; the built code (`crates/shell/src/signin.rs`) and HANDOFF say Escape ends
     the gate without lifting it. The guide follows the built behaviour.
  2. `docs/stage-5-plan.md` §4.1 lists wallpaper presets `aurora`, `dusk`, `moss`,
     `paper`; the code (`crates/shell/src/desktop.rs`) implements `aurora`, `dusk`, `moss`
     only, anything else falling back to `aurora`. The guide lists the three real ones.
  3. The plan's uninstall "remove everything" **checkbox** shipped as a **yes/no dialog**
     (flagged deviation in `installer/README-installer.md`, §6.3 requirement row); the
     guide describes the dialog.
  4. HANDOFF: the gate "does not hide the Windows taskbar itself, and its power buttons
     stand at the very bottom, so on a real PC check that the cover sits over the taskbar"
     — reflected in the FAQ rather than assumed away.
  5. The uninstall entry's hive depends on how the install ran (HKCU vs HKLM) — noted in
     section 7 so the owner looks in the right place.
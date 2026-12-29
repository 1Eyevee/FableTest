# Stage 4 plan: sign-in screen and lock

Status: planning, 2026-12-28. Nothing here is built yet. Per HANDOFF.md, the owner must
choose the sign-in approach before stage 4 is built; this document is the material for
that choice plus an implementation plan for the recommended option.

## 1. Context

From HANDOFF.md:

- The owner wants "their own sign-in screen, with no Windows look at all."
- The design line for stage 4: *Sign-in screen | Full screen | Blurred wallpaper, picture
  and name, glass password field, Sleep, Restart, Shut Down.*
- Three options were offered; none was chosen:
  1. *Recommended there.* Windows signs in silently at start-up, then a full-screen glass
     screen asks for the Windows password before showing the desktop.
  2. Keep the real Windows sign-in and only restyle it.
  3. Own welcome screen with no password.
- Hard limits: build in the cloud only, test only on GitHub's Windows machines, touch
  nothing on the owner's PC, replace no system files, inject into no other programs.
- Safety rules that interact with this stage: Ctrl+Alt+Shift+W always brings Windows back;
  the guard restarts the shell after crashes (off after three quick crashes); the Win key
  hook lets held combos like Win+L stay Windows'.
- Today `Act::Lock` calls `LockWorkStation()`, which shows the real Windows lock screen.

## 2. The technical wall that shapes everything

**A normal program cannot draw over the real Windows sign-in or lock screen.** LogonUI
runs on the winlogon/secure desktop, a separate desktop session that user-mode applications
in the interactive session cannot see or cover. The DWM host backdrop brush (our live
glass, `glass.rs`) only works inside a normal session. So there are exactly two ways to
put glass at the sign-in boundary:

- run *inside* LogonUI as a registered **credential provider** (a COM DLL Windows loads
  into its own process), or
- arrange for the machine to be **already signed in**, and cover the *unlocked desktop*
  with our own full-screen glass window that simulates signing in / locking.

Everything below follows from this. There is no third way that both looks like Windows
and is not Windows.

## 3. The approaches

### Approach A — silent sign-in + full-screen glass gate (HANDOFF option 1)

Windows is configured for automatic sign-in (`AutoAdminLogon` in
`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon`). At boot the owner lands in
an already-unlocked session; `glass.exe` starts immediately and raises a full-screen,
top-most glass window that covers everything: blurred wallpaper (the host backdrop brush
over the desktop sheet — the design's "blurred wallpaper" comes for free), account picture
and name, a glass password field, and Sleep / Restart / Shut Down buttons. The typed
password is checked against the real Windows account; only on success does the gate lift
and the desktop appear. The same window serves "Lock": the menu's Lock shows the gate
instead of calling `LockWorkStation()`.

Password checking, the one hard sub-problem:

- **A1, verify the real Windows password** with `LsaLogonUser` (MSV1_0 package,
  `advapi32`). No password is stored by us; the OS does the checking. *Uncertainty:*
  whether this works from a non-elevated interactive process must be proven with a spike
  on a real Windows machine (GitHub's runners are elevated, so CI would prove it there
  but not necessarily on the owner's PC). Some setups need `SeTcbPrivilege`. Microsoft
  accounts may not verify through MSV1_0 at all — needs the owner's answer on which kind
  of account they use.
- **A2, verify a Glass-set credential**: on first run the owner types a password (or PIN)
  once; we store a salted hash locally and check against it. No privileges, fully
  CI-testable, works with any account type — but it is a *second* password, not the
  Windows one, and it is only as strong as our hash storage.

Pros:

- The only approach that delivers the approved design exactly: real live blur, our own
  compositor, our own text rendering, every pixel ours. All of `glass.rs`, `gfx.rs`, the
  power actions (`Act::Sleep/Restart/ShutDown` already exist), the desktop sheet wallpaper
  and the keyboard-hook machinery are reused.
- No system files replaced, nothing injected — consistent with the stated safety rules.
- Testable on GitHub's machines: the gate is an ordinary window; CI can create a local
  test user, draw the gate, feed it wrong and right passwords, and screenshot it.
- Lockout-resistant by construction: the Ctrl+Alt+Shift+W hatch and the guard still work;
  a broken gate cannot brick the PC (worst case the desktop shows).
- Moderate effort; builds directly on stages 1–3.

Cons (must be told to the owner plainly):

- **It is a simulated lock, not a real one.** The session is already unlocked; the gate
  covers it. If the gate is gone (crash + guard gives up, the escape hatch, Task Manager
  via Ctrl+Alt+Del), the desktop is exposed. Ctrl+Alt+Del and the Ctrl+Alt+Shift+W hatch
  are on the accepted "cannot hide" list, so the gate is defeatable *by design* — safety
  was promised to outrank security here.
- **Auto-login stores the Windows password in the registry** (`DefaultPassword`, plainly
  readable by anything running as the owner, and by malware). This is a real security
  downgrade of the machine, which is exactly why HANDOFF says the owner must choose it.
- Setting auto-login needs admin (HKLM) — an owner-run, one-time elevated step; belongs
  with the stage 5 installer, not in stage 4 itself.
- A short flash of the real desktop between auto-login and the gate appearing (seconds).
  Reducible by starting the gate as early as possible (scheduled task at logon), not
  removable without replacing the shell, which decision 2 forbids.
- One auto-logged-in account only; other users would still use the real sign-in via
  Ctrl+Alt+Del → switch user.

### Approach B — custom credential provider (replace LogonUI itself)

A 64-bit COM DLL implementing `ICredentialProvider` (optionally the XAML credential
provider framework), registered under
`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{GUID}`.
Windows loads it into LogonUI on the real sign-in, lock and Ctrl+Alt+Del screens. The
password check stays with the system (fully secure), and no auto-login is needed.

Pros:

- The only approach that *replaces* the real sign-in screen: true security, works at boot,
  lock, and CAD, no plaintext password in the registry, no unlocked-session window.
- No simulated-lock caveats; the escape-hatch problem disappears (the hatch was always a
  way *out* of our shell, not out of a fake lock).

Cons:

- The glass design cannot be delivered. LogonUI renders the provider's UI itself (XAML at
  best); the DWM host backdrop brush, our compositor, `glass.rs` — none of it is
  available there. Blur would have to be faked with static images. The result is "a
  differently coloured Windows sign-in", not the approved design.
- Deep system integration: an admin-installed DLL loaded into a protected process. It is
  a legitimate extension point, but it sits badly with "nothing is injected into other
  programs" as the owner understands it, and it is the kind of thing antivirus software
  flags.
- High lockout risk: a faulty provider can hide the password prompt and lock the owner
  out; recovery means safe mode or manual registry work — on a PC we are forbidden to
  touch, guided only by documentation.
- Hard to develop and debug (COM inside LogonUI), and **not testable on GitHub CI**: it
  needs HKLM registration plus a reboot or a relock cycle. Every rule in HANDOFF's
  "how we work" section argues against it.
- High effort: a separate crate, COM plumbing, signing considerations, a recovery story.

### Approach C — keep the real sign-in, restyle what Windows allows

Set the lock-screen picture and colours through policy keys
(`HKLM\...\PersonalizationCSP`) and leave the password UI to Windows.

Pros: fully secure, trivial effort, zero lockout risk, no owner security decisions.
Cons: the owner explicitly rejected it — "no Windows look at all" — and restyling is
minimal anyway (picture and maybe accent colour; the field, tiles and layout stay
Windows). Worth keeping only as a *complement*: the same policy keys can prettify the
real sign-in that still appears on Ctrl+Alt+Del, at boot before auto-login kicks in, or
for other user accounts.

### Considered and excluded: custom shell

Replacing `Winlogon\Shell` (or wrapping Explorer in a stub that starts `glass.exe` first)
would remove the boot flash and is how classic custom shells work — but decision 2 says
Explorer keeps running as the shell and is only hidden. Excluded; noted so the boot flash
is understood as the price of that decision.

## 4. Comparison

| | A: gate over auto-login | B: credential provider | C: restyle Windows |
|---|---|---|---|
| Approved glass design | **Yes, exactly** | No (LogonUI's renderer) | No |
| "No Windows look at all" | **Yes** | Mostly, but still the Windows sign-in flow | No |
| Real security at the door | Simulated; session already unlocked | **Yes** | **Yes** |
| Password stored by us | A1: no / A2: a salted hash | No | No |
| Plaintext password in registry | Yes (auto-login) | No | No |
| Lockout risk | Low (hatch + guard survive) | **High** | None |
| Admin needed | Yes, once (auto-login, stage 5) | Yes (HKLM + DLL) | Policy keys: yes |
| Testable on GitHub CI | **Yes** (window + local test user) | No (needs reboot into LogonUI) | Partially |
| Fits "no injection, no system files" | **Yes** | Questionable | Yes |
| Effort | Moderate | High | Low |

## 5. Recommendation

**Approach A — the silent sign-in plus the full-screen glass gate — with the password
checked by the real Windows account (A1), falling back to a Glass-set credential (A2)
only if the spike below fails.**

Reasoning: A is the only option that delivers the approved design and the owner's
"no Windows look at all", the only one that respects the project's safety rules (no
injection, no system files, escape hatch intact), and the only one that can be built and
tested under the cloud-only / GitHub-CI constraint. B is the honest "truly secure"
alternative but cannot produce the glass, cannot be tested here, and carries lockout risk
on a PC nobody may touch. C was rejected by the owner but stays useful as a small
complement for the real screens that remain visible (CAD, pre-boot, other users).

A changes the machine's security posture, so — as HANDOFF requires — **the owner must
explicitly accept**: (1) the password sitting in the auto-login registry value, (2) the
gate being a cover over an already-unlocked session rather than a true lock, and (3) the
existing escape hatches (Ctrl+Alt+Del, Ctrl+Alt+Shift+W) remaining able to expose the
desktop. If the owner will not accept (1) and (2), the honest answer is C (or B, with
eyes open about its risks) — not A.

### Spike first (before any stage 4 build)

One day, on a GitHub Windows runner (allowed: cloud machines):

1. Create a local test user; from a *non-elevated* process (run as the logged-in user),
   call `LsaLogonUser` with the MSV1_0 package and the test user's name and password.
   Confirm: does it work without elevation? Does a wrong password fail cleanly? Does the
   logon session/token need cleanup (`LsaLogoffUser`, handle close)?
2. Check the same for a Microsoft-account-style login name, or find out whether the owner
   uses a local account (ask them — it decides whether A1 is even possible).
3. If A1 fails on a non-elevated process, A2 becomes the default and the owner is told
   their gate password is a Glass password, not the Windows one.

## 6. Implementation plan (Approach A)

Kept in the existing style: pure logic in `glass-core` with unit tests, Windows plumbing
in `glass-desktop`, event-queue window procedure, units of 1/96 inch.

### 6.1 `crates/core/src/signin.rs` (new, pure, unit-tested)

- Gate state machine: `Closed | SigningIn | WrongPassword(attempts) | CoolingDown | Open`,
  with the lockout policy (e.g. after 5 wrong tries, a 30 s cooldown, growing) as pure
  functions — `attempt(state) -> state`, `ready(state, now) -> bool`. Tests mirror the
  style of `guard.rs` and `search.rs`.
- Layout data for the gate: where the picture circle, name, password field and the three
  power buttons stand, from screen size — pure, like `launcher.rs` / `dock.rs`.
- Masking rule for the field (how many dots per character) as a pure function.
- `Config` additions in `config.rs`: a `signin` section —
  `enabled` (default true), `picture` (path; empty = painted initials circle),
  `mode` (`windows` | `glass`, set by the spike outcome), `hash` (A2 only: salted hash,
  never in the TOML in plain — stored separately, see 6.2).

### 6.2 `crates/shell/src/auth.rs` (new, Windows)

- `verify(mode, user, password) -> Result<bool>`:
  - `windows`: `LsaLogonUser` (MSV1_0) wrapper; needs new `windows` crate features
    (`Win32_Security_Authentication_Identity`, possibly `Win32_Security_Lsa`); always
    logs the session off and closes handles; maps NT statuses to friendly outcomes
    (wrong password / account disabled / cannot check).
  - `glass`: salted hash comparison (hash chosen once in the spike; e.g. PBKDF2 via
    `RSA Platform`-free pure-Rust crate or Windows CNG — decide in the spike). The hash
    file lives in `%LOCALAPPDATA%\GlassDesktop\` with tight ACLs; never logged.
- `current_account() -> (name, domain, display_name, picture_path)`:
  `GetUserNameExW(NameDisplay)` for the shown name; account picture from
  `%APPDATA%\Microsoft\Windows\AccountPictures` (fall back to a painted circle with the
  initial, matching the wallpaper presets' style).

### 6.3 `crates/shell/src/signin.rs` (new, Windows) — the gate window

- One full-screen glass window built from the existing `glass.rs` pieces
  (`WS_EX_NOREDIRECTIONBITMAP`, top-most, `DwmSetWindowAttribute`), sized to the primary
  screen (multi-screen noted as a known shortcut, like stage 2). Behind it: the desktop
  sheet, so the host backdrop brush gives the real "blurred wallpaper"; with
  `live_glass = false` it falls back to the painted gradient, as everywhere else.
- Content painted with the existing Direct2D surfaces: picture, name, one glass password
  field (masked dots + blinking caret — the caret is new; the search field has none yet,
  so this is the first place it gets built, and it can be lifted into search later),
  hint line ("Wrong password, try again" / cooldown countdown), and three glass buttons:
  Sleep, Restart, Shut Down, wired to the existing `Act::Sleep/Restart/ShutDown` handlers.
- Input: the gate takes the keyboard like the launcher does; while it is up it swallows
  keys (Enter submits, Escape does nothing — there is no dismissal), and the stage 3
  Alt+Tab hook and the Win key hook must be told "gate is up" so they stay quiet instead
  of opening the switcher/search. Ctrl+Alt+Del is the system's and stays (accepted list).
- Decisions to confirm with the owner while building:
  - **Ctrl+Alt+Shift+W while the gate is up**: keep it working (safety outranks the gate —
    recommended, and consistent with the promise), or make it call `LockWorkStation()`
    first so the real lock screen appears instead of the bare desktop. Either is honest;
    the first is simpler and matches "the way back to Windows at any time".
  - **Win+L**: today the hook lets it through to Windows. For a Glass lock, the hook must
    start swallowing Win+L and showing the gate instead. This changes the stated hook
    policy ("Win+E, Win+L … stay Windows'") for one combo — ask before doing it.
- Session events: `WTSRegisterSessionNotification` on the host window; on
  `WTS_SESSION_LOCK`/`UNLOCK` and resume-from-sleep, if the gate mode is "locked", raise
  the gate again. This covers: the owner resumed from sleep, or used CAD → Lock and came
  back through the *real* unlock — the gate re-covers the session afterwards.
- Lock-state marker: `%LOCALAPPDATA%\GlassDesktop\gate.txt` exists while the gate is up
  (same pattern as `taskbar.txt`). A restarted instance reads it and re-raises the gate,
  so a crash-while-locked + guard-restart ends locked, not exposed. Deleted on success.

### 6.4 Wiring into the existing program

- `app.rs`: `Act::Lock` shows the gate (in `locked` mode) instead of `LockWorkStation()`;
  the menu keeps a "Back to Windows" path per the safety rules. New events in the queue
  (`Ev::Gate(...)`) follow the existing pattern — the window procedure only queues.
- `main.rs`: `--gate` draws the gate standalone (CI smoke test and manual checking);
  `--lock` asks a running copy to lock (same pattern as `--search` / `--launcher`, via
  the registered message in `win.rs`); `--unlock-test` is *not* added — no backdoor.
- Boot order: at logon, `glass.exe` must start before anything else is lookable at.
  Stage 4 ships the pieces; stage 5's installer registers the Run/scheduled-task entry
  and (elevated, once) the `AutoAdminLogon` keys, with the owner's password typed by the
  owner, never by us. Documented manual steps for testers meanwhile.
- Guard: unchanged in rule, but its restart path must honour `gate.txt` (6.3).

### 6.5 Testing (GitHub's Windows machines only)

- Unit: `glass-core` state machine, layout, masking, cooldown — run in CI as today.
- CI smoke additions (`smoke.ps1`): create a local user `gateuser` with `net user`;
  run `glass.exe --gate`; screenshot (blur will be black on the runner — layout only,
  same as today's `live_glass = false`); send a wrong password (expect the error state,
  screenshot); send the right one (expect the gate to close, screenshot); trigger the
  lockout policy with 5 wrong tries (expect the cooldown text). Kill the process while
  the gate is up, let the guard restart it, and check `gate.txt` re-raises the gate.
- Not testable in CI, documented for the owner: the real auto-login boot flow (needs a
  reboot), the live blur, `LsaLogonUser` on the owner's actual account type. The spike
  (section 5) covers the first of these on a runner.

### 6.6 Milestones (pull requests into `main`, one per milestone)

1. **PR 4a** — spike result written up; `core::signin` state machine + layout + config
   section, unit-tested. No Windows code yet.
2. **PR 4b** — `shell::auth` (both backends behind the spike's decision) + `--auth-check`
   debug flag; CI creates a test user and exercises wrong/right password.
3. **PR 4c** — the gate window: `shell::signin`, `--gate`, painting, input, power
   buttons; CI smoke screenshots.
4. **PR 4d** — integration: `Act::Lock` → gate, `--lock`, session events, `gate.txt` +
   guard interaction, Win+L decision applied; CI smoke for the lock/restart path.
5. Docs: HANDOFF.md updated (stage 4 state, the security disclosure the owner accepted,
   the new shortcuts); stage 5 picks up the installer side (auto-login keys, start with
   Windows).

## 7. Open questions for the owner (ask before building, per HANDOFF)

1. **Accept the security trade of Approach A?** Plaintext-in-registry auto-login password;
   the gate is a cover over an unlocked session; CAD and the escape hatch can expose the
   desktop. If not: C (secure, but Windows-looking) or B (secure, glass-less, lockout
   risk, untestable here).
2. **Local account or Microsoft account?** Decides whether A1 (real Windows password) is
   possible at all, or whether the gate uses A2 (a Glass-set password).
3. **Win+L**: may the hook swallow it to show the Glass lock, or does it stay Windows'?
4. **Ctrl+Alt+Shift+W while locked**: keep it as the bare way back to Windows (safety
   first), or route it through the real lock screen?
5. One auto-logged-in account is assumed; other user accounts keep the real sign-in. OK?
6. Boot flash of a few seconds of real desktop before the gate appears — accepted?
   (Removing it means replacing the shell, which decision 2 forbids.)

## 8. Risks if we proceed with A

| Risk | Mitigation |
|---|---|
| `LsaLogonUser` needs elevation on the owner's PC | Spike first (section 5); A2 fallback; tell the owner plainly which mode shipped |
| Gate crash + guard exhaustion exposes the desktop | `gate.txt` re-raise; guard already restarts; disclose the three-strikes rule covers this case too |
| Owner forgets a Glass-set password (A2) | Document the reset path (delete the hash file → re-setup) in the stage 6 guide; never store the password itself |
| Auto-login password readable by malware | Unavoidable with `AutoAdminLogon`; disclosed and accepted in question 1; BitLocker does not help against runtime reads |
| Real lock screen still appears sometimes (CAD, resume policy, other users) | Prettify it with the C policy keys as a complement; document when it happens |
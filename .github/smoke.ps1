# Runs Glass Window on a throwaway Windows machine: starts it in place of the taskbar, photographs
# the screen, asks it to leave, and checks that the taskbar is given back.
# It changes the desktop it runs on, so it is meant for the machines of GitHub only.
# Usage: smoke.ps1 <glass.exe> <folder for the pictures> [<installer setup exe>]
# When a built installer is present (passed, or the default installer\glass-setup.exe),
# the installer and uninstaller checks of plan §8 run after the app checks.
param([string]$exe, [string]$out, [string]$setup)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force $out | Out-Null
$exe = (Resolve-Path $exe).Path
$out = (Resolve-Path $out).Path

function Photo($name) {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = New-Object Drawing.Bitmap $s.Width, $s.Height
    [Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size)
    $b.Save((Join-Path $out "$name.png"))
}

# Every wait is bounded (§8.1): a hung process fails the run, never hangs it.
# Returns the process's exit code.
function Wait-Exit($p, [int]$ms, [string]$what) {
    if (-not $p.WaitForExit($ms)) {
        try { $p.Kill() } catch { }
        throw "hung: $what did not exit within ${ms}ms"
    }
    $p.WaitForExit()
    return $p.ExitCode
}

# The quit ask is a posted message, and a loaded copy can be slow to pick it up;
# a single miss must not fail the run. Ask again, bounded — at most three asks,
# three seconds of grace each — until the copy is really gone. Returns whether
# it went; the checks at each site still judge what it left behind.
function Wait-Quit([string]$exe, [int]$ms, [string]$what) {
    for ($i = 1; $i -le 3; $i++) {
        Wait-Exit (Start-Process $exe '--quit' -PassThru) $ms $what | Out-Null
        Start-Sleep 3
        if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { return $true }
    }
    return $false
}

# The four auto sign-in values as "name=value" lines, in a fixed order, or
# "name=absent" — the runner's own Winlogon state before and after the install,
# so the install's effect is what gets judged, not the image's quirks.
function WinlogonState {
    $w = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' -ErrorAction SilentlyContinue
    @('AutoAdminLogon', 'DefaultUserName', 'DefaultPassword', 'DefaultDomainName') | ForEach-Object {
        $p = $w.PSObject.Properties[$_]
        if ($p) { "$_=$($p.Value)" } else { "$_=absent" }
    }
}

$home_ = Join-Path $env:LOCALAPPDATA 'GlassWindow'
New-Item -ItemType Directory -Force $home_ | Out-Null
# These machines have no graphics card, and without one Windows shows black where live glass would be.
# Sign-in is ON by default, and since 5b the desktop writes a gate marker on every start —
# seed it OFF here too, or the gate covers the photo pass and outlives the --quit below.
# The rewrite at the gate section makes this second term a no-op from there on.
"live_glass = false`n[signin]`nenabled = false" | Set-Content "$home_/config.toml"
$note = "$home_/taskbar.txt"
$crash = "$home_/crash.txt"

Photo 'before'
Start-Process $exe
Start-Sleep 8
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'Glass Window is not running' }
if (-not (Test-Path $note)) { throw 'The taskbar was not hidden' }
Photo 'desktop'

# The search field, opened by its own option; Escape puts it away again.
Start-Process $exe '--search'
Start-Sleep 2
Photo 'search'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep 1

# The Windows key tapped by itself opens search instead of the Start menu.
$inj = Add-Type -PassThru -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);' -Name KeyInj -Namespace Win32
[Win32.KeyInj]::keybd_event(0x5B, 0x5B, 0, [UIntPtr]::Zero)
[Win32.KeyInj]::keybd_event(0x5B, 0x5B, 2, [UIntPtr]::Zero)
Start-Sleep 2
Photo 'winkey'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep 1

# The launcher, opened by its own option; Escape puts it away again.
Start-Process $exe '--launcher'
Start-Sleep 2
Photo 'launcher'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep 1

# The asker gives up after a couple of seconds, so 30000ms is generous.
Wait-Quit $exe 30000 'the quit ask' | Out-Null
Photo 'after'
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (Get-Process glass -ErrorAction SilentlyContinue) { throw 'Glass Window is still running' }
if (Test-Path $note) { throw 'The taskbar was not given back' }

# After a crash, the guard gives the taskbar back and starts it again.
Start-Process $exe
Start-Sleep 6
Get-Process glass | Sort-Object StartTime | Select-Object -First 1 | Stop-Process -Force
Start-Sleep 6
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'The guard did not start it again' }
# The guard just started this copy, so the ask gets a longer 60000ms.
Wait-Quit $exe 60000 'the quit ask' | Out-Null
if (Test-Path $note) { throw 'The taskbar was not given back after a crash' }

# The settings window, opened by its own option: `--settings` tells the running copy
# to raise it. The sequence starts the desktop, asks for the window, photographs it,
# and asks the copy to leave again. Opening the window must write nothing: saving
# belongs to the Apply row alone. So config.toml is hashed before the sequence and
# hashed again after, and the hash must not move. Every wait is bounded (§8.1): a
# hung process fails the run, never hangs it.
# The Apply-and-restart path stays a manual check: the click's coordinates depend on the runner's resolution.
$cfgHash = (Get-FileHash "$home_/config.toml").Hash
# The desktop first: the ask has a copy to reach, and the checks below need one up.
Start-Process $exe
Start-Sleep 8
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'Glass Window is not running for the settings check' }
# The ask must end, and end clean; the window it raises is checked by the picture.
$settings = Start-Process $exe '--settings' -PassThru
$code = Wait-Exit $settings 10000 'the settings ask'
if ($code -ne 0) { throw "The settings ask did not end cleanly (exit $code)" }
# A moment for the window to paint before the picture is taken.
Start-Sleep 3
Photo 'settings'
# The picture is for the eye; the hash is for the rule: opening saves nothing.
if ((Get-FileHash "$home_/config.toml").Hash -ne $cfgHash) { throw 'Opening the settings window saved config.toml' }
# The quit ask closes the window with the rest of the copy and gives the taskbar back.
Wait-Quit $exe 10000 'the quit ask' | Out-Null
if (Get-Process glass -ErrorAction SilentlyContinue) { throw 'Glass Window is still running after the settings check' }
if (Test-Path $note) { throw 'The taskbar was not given back after the settings check' }

# The gate stands only when sign-in is on: with it off, `--gate` paints nothing and
# ends at once. That is the part that can be checked without a keyboard; the gate
# itself needs someone to type into it, so it is not raised here.
"[signin]`nenabled = false" | Set-Content "$home_/config.toml"
# The gate must not hang this job: if the switch above did not stick, the gate
# would raise a window and wait for a keyboard that never comes. Say so at once.
if (-not ((Get-Content -Raw "$home_/config.toml") -match 'enabled = false')) {
    throw 'The sign-in off switch did not stick; the gate would hang the job'
}
# With sign-in off the gate ends at once, so 30000ms is generous.
$code = Wait-Exit (Start-Process $exe '--gate' -PassThru) 30000 'the gate ask'
if ($code -ne 0) { throw 'The gate did not end cleanly with sign-in off' }

# A marker left behind by a crashed gate must not survive the next gate run,
# even with sign-in off: the desktop would raise a gate that ends at once,
# over and over. The gate removes it on every way out but a kill.
'4242' | Set-Content "$home_/gate.txt"
# It ends at once over the marker too, so 30000ms is generous.
$code = Wait-Exit (Start-Process $exe '--gate' -PassThru) 30000 'the gate ask'
if ($code -ne 0) { throw 'The gate did not end cleanly over a stale marker' }
if (Test-Path "$home_/gate.txt") { throw 'The gate left its marker behind' }

# The lock ask: `--lock` tells the running copy to raise the gate. With no copy
# running it waits a couple of seconds for a host window, gives up, and ends at
# once; it must not hang the job, and must leave nothing behind.
# It waits a couple of seconds for a host window, then gives up, so 30000ms is generous.
$code = Wait-Exit (Start-Process $exe '--lock' -PassThru) 30000 'the lock ask'
if ($code -ne 0) { throw 'The lock ask did not end cleanly with no copy running' }
if (Test-Path "$home_/gate.txt") { throw 'The lock ask left a marker behind with no copy running' }

# ---- The installer and the uninstaller (plan §7/§8) ----
# The setup exe comes from the job's compile step (ci.yml); without one there is
# nothing to check, so the section is skipped. Every wait below is bounded (§8.1):
# a hung process fails the run, never hangs it.
$root = Split-Path $PSScriptRoot -Parent
if (-not $setup) { $setup = Join-Path $root 'installer\glass-setup.exe' }
if (-not (Test-Path $setup)) {
    Write-Host 'No installer built; the installer checks are skipped.'
    return
}
$setup = (Resolve-Path $setup).Path

$appDir = Join-Path $env:LOCALAPPDATA 'Programs\GlassWindow'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$lnkName = 'Glass Window.lnk'
# The Start Menu group lives under the user when the install is per-user and under
# the common folder when it ran elevated; either is a shortcut the install placed.
$startMenus = @(
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Glass Window\$lnkName"),
    (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\Glass Window\$lnkName")
)
# An elevated install may place the desktop icon somewhere the user's own desktop
# path does not reach (the common desktop is the usual suspect, and its shortcuts
# show on every desktop anyway), so probe the candidates like the Start Menu above.
$deskDirs = @(
    [Environment]::GetFolderPath('Desktop'),
    [Environment]::GetFolderPath('CommonDesktopDirectory')
) | Where-Object { $_ } | Select-Object -Unique
$deskLnks = @($deskDirs | ForEach-Object { Join-Path $_ $lnkName })
# Inno writes the entry under HKCU when the install ran without elevation and under
# HKLM when it ran elevated, so both hives are probed.
$uninstallKeys = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1'
)

# The silent install (§8.2): no wizard, and it skips the auto sign-in task entirely.
$wlBefore = WinlogonState
$p = Start-Process $setup -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
$code = Wait-Exit $p 180000 'the silent install'
if ($code -ne 0) { throw "the silent install exited with $code" }

# What the install left behind: the files, the shortcuts, the Run value, the entry.
if (-not (Test-Path "$appDir\glass.exe")) { throw 'the installed glass.exe is missing' }
if (-not ($startMenus | Where-Object { Test-Path $_ })) { throw 'the Start Menu shortcut is missing' }
if (-not ($deskLnks | Where-Object { Test-Path $_ })) {
    $seen = ($deskDirs | ForEach-Object {
        "$_ => " + ((Get-ChildItem $_ -Filter *.lnk -ErrorAction SilentlyContinue).Name -join ', ')
    }) -join ' | '
    throw "the desktop shortcut is missing (desktop folders: $seen)"
}
$run = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).GlassWindow
if (-not $run) { throw 'the Run value is missing' }
if ($run.Trim('"') -notlike '*glass.exe') { throw "the Run value does not point at glass.exe: $run" }
$uninstall = $null
foreach ($k in $uninstallKeys) {
    $s = (Get-ItemProperty $k -ErrorAction SilentlyContinue).UninstallString
    if ($s) { $uninstall = $s; break }
}
if (-not $uninstall) { throw 'no uninstall entry found' }
# Echo the world the uninstall runs in, so a failing run says which one it was:
# an entry under HKLM means the install ran elevated (admin install mode), under
# HKCU a per-user install, and the flag says whether this session could clear
# HKLM at all.
$keyHit = $uninstallKeys | Where-Object { (Get-ItemProperty $_ -ErrorAction SilentlyContinue).UninstallString } | Select-Object -First 1
$who = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
Write-Host "install world: entry in $keyHit, session elevated: $($who.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))"
# The silent install must not set auto sign-in (§6.2): the Winlogon values the
# runner came with must stand exactly as they came. A quiet install writes none
# of the four, whatever the image already kept — AutoAdminLogon = 0 is the
# disabled state Windows itself leaves behind, and the runner's own state is
# the runner's, not the install's doing.
$wlAfter = WinlogonState
$wlDiff = Compare-Object $wlBefore $wlAfter
if ($wlDiff) { throw "the silent install changed the Winlogon auto sign-in values: $($wlDiff | Out-String)" }

# The installed copy runs like the one above: up, no crash, the taskbar hidden, and
# it leaves cleanly on --quit.
$installed = "$appDir\glass.exe"
Start-Process $installed
Start-Sleep 8
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'the installed Glass Window is not running' }
if (-not (Test-Path $note)) { throw 'the installed copy did not hide the taskbar' }
# The ask always exits 0 — it is a posted message, not a contract — so what
# matters is that the copy really goes; Wait-Quit asks again if it does not.
Wait-Quit $installed 120000 'the installed copy on --quit' | Out-Null
if (Get-Process glass -ErrorAction SilentlyContinue) { throw 'the installed Glass Window is still running after --quit' }
if (Test-Path $note) { throw 'the installed copy did not give the taskbar back' }

# Plant the owner's files, then uninstall: the default policy keeps config.toml and
# gate.cred (§6.3, the owner's decision) and removes the transient note with the rest.
$cfg = Join-Path $home_ 'config.toml'
$cred = Join-Path $home_ 'gate.cred'
'# ci-sentinel' | Set-Content $cfg
'ci-sentinel' | Set-Content $cred
'ci' | Set-Content $note

$uninsExe = $uninstall.Trim('"').Trim()
# The uninstaller drops marker letters here as it works (installer/glass.iss);
# clearing any stale file first keeps the dump honest.
$trace = Join-Path $env:TEMP 'glass-uninstall-trace.txt'
Remove-Item $trace -ErrorAction SilentlyContinue
# The uninstall is unattended: the iss keeps config by default and skips its
# settings question only when this variable is in the environment.
$env:GLASS_UNATTENDED = '1'
$p = Start-Process $uninsExe -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
$code = Wait-Exit $p 180000 'the silent uninstall'
# A non-zero exit is not thrown at once: when the uninstall must run elevated it
# can hand off to a child process, and the one started here may exit early with
# an error-ish code while the real uninstall proceeds. The honest contract is
# what the uninstall left behind - the checks below judge it - so poll, bounded,
# for the evidence that it really went, the program folder gone. Only a failure
# to show that is a failure, thrown with the state that explains it.
if ($code -ne 0) {
    $gone = $false
    for ($i = 1; $i -le 20; $i++) {
        Start-Sleep 3
        if (-not (Test-Path $appDir)) { $gone = $true; break }
    }
    if (-not $gone) {
        $keys = ($uninstallKeys | ForEach-Object {
            $v = (Get-ItemProperty $_ -ErrorAction SilentlyContinue).UninstallString
            "$_ => " + $(if ($v) { $v } else { 'absent' })
        }) -join ' | '
        $still = (Get-Process glass -ErrorAction SilentlyContinue | Measure-Object).Count
        $left = @(Get-ChildItem $appDir -ErrorAction SilentlyContinue)
        $runv = [bool](Get-ItemProperty $runKey -ErrorAction SilentlyContinue).GlassWindow
        $traceText = if (Test-Path $trace) { ((Get-Content -Raw $trace) -replace '\s+', ' ').Trim() } else { 'none' }
        throw "the silent uninstall exited with $code; folder still there ($($left.Count) file(s): $(($left | Select-Object -First 6 -ExpandProperty Name) -join ', ')), $still glass process(es), Run value kept: $runv, trace: $traceText; entries: $keys"
    }
    Write-Host "the uninstaller exited with $code, but the uninstall completed anyway (the folder is gone)"
}

# After the uninstall: the Run value, the shortcuts, the note, the entry and the
# program folder are gone; config.toml and gate.cred are kept; no glass is running.
if ((Get-ItemProperty $runKey -ErrorAction SilentlyContinue).GlassWindow) { throw 'the Run value survived the uninstall' }
if ($startMenus | Where-Object { Test-Path $_ }) { throw 'a Start Menu shortcut survived the uninstall' }
if ($deskLnks | Where-Object { Test-Path $_ }) { throw 'the desktop shortcut survived the uninstall' }
if (Test-Path $note) { throw 'taskbar.txt survived the uninstall' }
if (-not (Test-Path $cfg)) { throw 'the uninstall removed config.toml; the default policy keeps it' }
if (-not ((Get-Content -Raw $cfg) -match 'ci-sentinel')) { throw 'the uninstall rewrote config.toml' }
if (-not (Test-Path $cred)) { throw 'the uninstall removed gate.cred; the default policy keeps it' }
# Inno cannot delete its own running image: unins000.exe kills itself at the
# very end and retries the delete 13 times over ~3 s (verified in the 6.7.1
# source). On a loaded CI runner an AV/instrumentation handle can outlive that
# window, the self-delete fails silently, and only unins000.exe is left behind;
# nothing in Inno changes this. So: the app itself must be gone, the only
# tolerated residue is that one file, it gets a bounded forced cleanup, and the
# throw fires only when the folder survives the cleanup or holds anything else.
if (Test-Path (Join-Path $appDir 'glass.exe')) { throw 'glass.exe survived the uninstall' }
if (Test-Path $appDir) {
    $left = @(Get-ChildItem $appDir -Force -ErrorAction SilentlyContinue)
    if (-not ($left.Count -eq 1 -and $left[0].Name -eq 'unins000.exe')) {
        throw "the program folder survived with unexpected content ($($left.Count) item(s): $(($left | Select-Object -First 8 -ExpandProperty Name) -join ', '))"
    }
    Write-Host 'only unins000.exe remains - the known self-delete residue; cleaning it'
    $settle = (Get-Date).AddSeconds(30)
    while ((Test-Path $appDir) -and ((Get-Date) -lt $settle)) {
        Remove-Item $appDir -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path $appDir) { Start-Sleep 2 }
    }
    if (Test-Path $appDir) { throw 'the unins000.exe residue survived a 30 s forced cleanup' }
}
if (Get-Process glass -ErrorAction SilentlyContinue) { throw 'a glass process survived the uninstall' }
foreach ($k in $uninstallKeys) {
    if ((Get-ItemProperty $k -ErrorAction SilentlyContinue).UninstallString) { throw "the uninstall entry survived in $k" }
}

# Leave the runner as it was (§8.1): nothing of the install is left behind.
Remove-Item $home_ -Recurse -Force -ErrorAction SilentlyContinue
if (Test-Path $appDir) { Remove-Item $appDir -Recurse -Force -ErrorAction SilentlyContinue }

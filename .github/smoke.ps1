# Runs Glass Desktop on a throwaway Windows machine: starts it in place of the taskbar, photographs
# the screen, asks it to leave, and checks that the taskbar is given back.
# It changes the desktop it runs on, so it is meant for the machines of GitHub only.
# Usage: smoke.ps1 <glass.exe> <folder for the pictures>
param([string]$exe, [string]$out)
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

$home_ = Join-Path $env:LOCALAPPDATA 'GlassDesktop'
New-Item -ItemType Directory -Force $home_ | Out-Null
# These machines have no graphics card, and without one Windows shows black where live glass would be.
"live_glass = false" | Set-Content "$home_/config.toml"
$note = "$home_/taskbar.txt"
$crash = "$home_/crash.txt"

Photo 'before'
Start-Process $exe
Start-Sleep 8
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'Glass Desktop is not running' }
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

Start-Process $exe '--quit' -Wait
Start-Sleep 4
Photo 'after'
if (Test-Path $crash) { throw (Get-Content -Raw $crash) }
if (Test-Path $note) { throw 'The taskbar was not given back' }
if (Get-Process glass -ErrorAction SilentlyContinue) { throw 'Glass Desktop is still running' }

# After a crash, the guard gives the taskbar back and starts it again.
Start-Process $exe
Start-Sleep 6
Get-Process glass | Sort-Object StartTime | Select-Object -First 1 | Stop-Process -Force
Start-Sleep 6
if (-not (Get-Process glass -ErrorAction SilentlyContinue)) { throw 'The guard did not start it again' }
Start-Process $exe '--quit' -Wait
Start-Sleep 4
if (Test-Path $note) { throw 'The taskbar was not given back after a crash' }

# The gate stands only when sign-in is on: with it off, `--gate` paints nothing and
# ends at once. That is the part that can be checked without a keyboard; the gate
# itself needs someone to type into it, so it is not raised here.
"[signin]`nenabled = false" | Set-Content "$home_/config.toml"
# The gate must not hang this job: if the switch above did not stick, the gate
# would raise a window and wait for a keyboard that never comes. Say so at once.
if (-not ((Get-Content -Raw "$home_/config.toml") -match 'enabled = false')) {
    throw 'The sign-in off switch did not stick; the gate would hang the job'
}
$gate = Start-Process $exe '--gate' -Wait -PassThru
if ($gate.ExitCode -ne 0) { throw 'The gate did not end cleanly with sign-in off' }

# A marker left behind by a crashed gate must not survive the next gate run,
# even with sign-in off: the desktop would raise a gate that ends at once,
# over and over. The gate removes it on every way out but a kill.
'4242' | Set-Content "$home_/gate.txt"
$gate = Start-Process $exe '--gate' -Wait -PassThru
if ($gate.ExitCode -ne 0) { throw 'The gate did not end cleanly over a stale marker' }
if (Test-Path "$home_/gate.txt") { throw 'The gate left its marker behind' }

# The lock ask: `--lock` tells the running copy to raise the gate. With no copy
# running it waits a couple of seconds for a host window, gives up, and ends at
# once; it must not hang the job, and must leave nothing behind.
$lock = Start-Process $exe '--lock' -Wait -PassThru
if ($lock.ExitCode -ne 0) { throw 'The lock ask did not end cleanly with no copy running' }
if (Test-Path "$home_/gate.txt") { throw 'The lock ask left a marker behind with no copy running' }

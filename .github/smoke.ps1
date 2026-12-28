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

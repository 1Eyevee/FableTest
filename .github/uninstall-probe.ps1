# The fast probe lane for the Inno uninstaller problem: ci.yml runs the full pipeline,
# this one silently installs and uninstalls and dumps what the uninstall left behind,
# so a failing run says which statement of the config block killed it.
# Usage: uninstall-probe.ps1 [<setup exe>] [<dump file>]
# Defaults: installer\glass-setup.exe at the repo root, probe-dump.txt in the cwd.
param([string]$setup, [string]$dump)
$ErrorActionPreference = 'Stop'

# Every wait is bounded, as in smoke.ps1 (§8.1): a hung process fails the run,
# never hangs it. Returns the process's exit code.
function Wait-Exit($p, [int]$ms, [string]$what) {
    if (-not $p.WaitForExit($ms)) {
        try { $p.Kill() } catch { }
        throw "hung: $what did not exit within ${ms}ms"
    }
    $p.WaitForExit()
    return $p.ExitCode
}

$root = Split-Path $PSScriptRoot -Parent
if (-not $setup) { $setup = Join-Path $root 'installer\glass-setup.exe' }
$setup = (Resolve-Path $setup).Path
if (-not $dump) { $dump = 'probe-dump.txt' }

# Seed the gate marker OFF exactly like smoke.ps1 does, so a copy started during
# the probe never raises the gate over the run.
$home_ = Join-Path $env:LOCALAPPDATA 'GlassWindow'
New-Item -ItemType Directory -Force $home_ | Out-Null
"live_glass = false`n[signin]`nenabled = false" | Set-Content "$home_/config.toml"

# The three registry keys smoke.ps1 probes: Inno writes the entry under HKLM when
# the install ran elevated and under HKCU when it ran per-user.
$uninstallKeys = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GlassWindow_is1'
)
$appDir = Join-Path $env:LOCALAPPDATA 'Programs\GlassWindow'
$trace = Join-Path $env:TEMP 'glass-uninstall-trace.txt'

# The silent install (§8.2): no wizard, and it skips the auto sign-in task entirely.
$p = Start-Process $setup -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
$code = Wait-Exit $p 180000 'the silent install'
if ($code -ne 0) { throw "the silent install exited with $code" }

$uninstall = $null
foreach ($k in $uninstallKeys) {
    $s = (Get-ItemProperty $k -ErrorAction SilentlyContinue).UninstallString
    if ($s) { $uninstall = $s; break }
}
if (-not $uninstall) { throw 'no uninstall entry found' }
$uninsExe = $uninstall.Trim('"').Trim()

# The silent uninstall with the same flags. The dump runs even when this step hangs
# or dies: the probe exists to leave evidence behind, never to stop at the first sign.
$code = $null
try {
    # Clearing any stale trace first keeps the dump honest, as in smoke.ps1.
    Remove-Item $trace -ErrorAction SilentlyContinue
    # glass.iss keeps the config and skips the question only when GLASS_UNATTENDED is
    # set, so the probe sets it here - the uninstaller inherits it from this process.
    $env:GLASS_UNATTENDED = '1'
    $p = Start-Process $uninsExe -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
    $code = Wait-Exit $p 180000 'the silent uninstall'
} finally {
    $lines = @()
    $lines += 'uninstall exit code: ' + $(if ($null -ne $code) { $code } else { 'none - the wait ended in a hang or an error' })
    if (Test-Path $trace) {
        $lines += "trace ($trace):"
        $lines += @(Get-Content $trace)
    } else {
        $lines += 'trace: none'
    }
    if (Test-Path $appDir) {
        $lines += "program folder ($appDir):"
        $lines += @(Get-ChildItem $appDir -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    } else {
        $lines += 'program folder: absent'
    }
    foreach ($k in $uninstallKeys) {
        $v = (Get-ItemProperty $k -ErrorAction SilentlyContinue).UninstallString
        $lines += "$k => " + $(if ($v) { $v } else { 'absent' })
    }
    $lines | ForEach-Object { Write-Host $_ }
    $lines | Set-Content $dump
    Write-Host "the dump is saved to $dump"
}
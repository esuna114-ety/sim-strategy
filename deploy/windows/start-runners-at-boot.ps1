# Make this PC's CI runners (sim-strategy's, sim-core's and Legion's) start when Windows boots,
# without anyone logging in: after a Windows Update restart, or while you are
# away, CI keeps working. Run it in PowerShell **as administrator**:
#
#   powershell -ExecutionPolicy Bypass -File .\start-runners-at-boot.ps1
#
# How: each runner's scheduled task gets an "at startup" trigger and runs as
# you with "run whether you are logged on or not" without storing your
# password (Task Scheduler's S4U mode). Such tasks can reach the internet but
# not network shares, which CI doesn't need. One more task starts WSL at boot
# and keeps it running, which keeps every WSL runner (every project's)
# online. Works on Windows 11 Home. It is the same script as sim-core's, widened
# to every project's runner tasks, so running either one covers all of them.
#
# Safe to run again. setup-ci-runner.ps1 runs it at the end. If you re-run
# Legion's own setup script, run this one again afterwards: Legion's script
# puts its Windows runner back to starting at log-in.

$ErrorActionPreference = 'Stop'
$Distro = 'Ubuntu-24.04'

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw 'Run this in PowerShell opened with "Run as administrator".' }

$user = "$env:USERDOMAIN\$env:USERNAME"
# S4U: runs as you, logged on or not, no password stored.
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType S4U -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0 -AllowStartIfOnBatteries `
    -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew `
    -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
# At boot, and at log-in as a safety net (a second start is ignored).
$triggers = @(
    (New-ScheduledTaskTrigger -AtStartup),
    (New-ScheduledTaskTrigger -AtLogOn -User $user)
)

Write-Host "`n==> Windows runners: start at boot" -ForegroundColor Cyan
$windowsTasks = Get-ScheduledTask | Where-Object {
    $_.TaskName -like '* CI runner (Windows*'
}
if (-not $windowsTasks) { Write-Host '    No Windows runner tasks found (run setup-ci-runner.ps1 first).' -ForegroundColor Yellow }
foreach ($task in $windowsTasks) {
    $action = $task.Actions | Select-Object -First 1
    Register-ScheduledTask -TaskName $task.TaskName -Action $action -Trigger $triggers `
        -Principal $principal -Settings $settings -Force | Out-Null
    Write-Host "    $($task.TaskName): starts at boot" -ForegroundColor Green
}

Write-Host "`n==> WSL runners: start WSL at boot and keep it up" -ForegroundColor Cyan
# The old per-project tasks only started WSL at log-in; this one replaces them.
foreach ($old in 'sim-core CI runner (WSL)', 'Legion CI runner (WSL)') {
    if (Get-ScheduledTask -TaskName $old -ErrorAction SilentlyContinue) {
        Unregister-ScheduledTask -TaskName $old -Confirm:$false
        Write-Host "    Replaced '$old'"
    }
}
# WSL shuts a distro down when no Windows program is attached to it, even
# with systemd services running, so this task stays attached forever. The
# runner services inside are enabled in systemd and start with it.
# The commands live in two small files so the task itself has no arguments
$runnerRoot = 'C:\actions-runner'
New-Item -ItemType Directory -Force -Path $runnerRoot | Out-Null
$inner = "#!/bin/sh`nsystemctl start 'actions.runner.*' 2>/dev/null`nexec sleep infinity`n"
$innerFile = Join-Path $runnerRoot 'ci-keep-wsl-up.sh'
[IO.File]::WriteAllText($innerFile, $inner, (New-Object Text.UTF8Encoding $false))
wsl.exe -d $Distro -u root -- install -m 755 /mnt/c/actions-runner/ci-keep-wsl-up.sh /usr/local/bin/ci-keep-wsl-up
if ($LASTEXITCODE -ne 0) { throw "Couldn't install the keep-up script in $Distro (see above)." }
$cmdFile = Join-Path $runnerRoot 'ci-keep-wsl-up.cmd'
Set-Content -Path $cmdFile -Encoding ASCII -Value "@`"%SystemRoot%\System32\wsl.exe`" -d $Distro -u root -- /usr/local/bin/ci-keep-wsl-up"
$keepUp = New-ScheduledTaskAction -Execute $cmdFile -WorkingDirectory $runnerRoot
try {
    Register-ScheduledTask -TaskName 'CI runners - keep WSL up' -Action $keepUp -Trigger $triggers `
        -Principal $principal -Settings $settings -Force | Out-Null
} catch {
    # Some Windows builds refuse a restart policy on this kind of task; retry without it.
    $plain = New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0 -AllowStartIfOnBatteries `
        -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName 'CI runners - keep WSL up' -Action $keepUp -Trigger $triggers `
        -Principal $principal -Settings $plain -Force | Out-Null
}
Write-Host "    'CI runners - keep WSL up' starts at boot" -ForegroundColor Green

Write-Host "`n==> Starting WSL's keep-up task now" -ForegroundColor Cyan
# The Windows runners already running from your log-in keep going; from the
# next restart on, they start at boot.
if ((Get-ScheduledTask -TaskName 'CI runners - keep WSL up').State -ne 'Running') {
    Start-ScheduledTask -TaskName 'CI runners - keep WSL up'
}
Write-Host '    Started' -ForegroundColor Green

Write-Host "`nTo test: restart the PC and, before logging in, open the runners pages on" -ForegroundColor Green
Write-Host 'GitHub from your phone (each repository: Settings > Actions > Runners).'
Write-Host 'Every runner should come back Idle within a minute or two.'

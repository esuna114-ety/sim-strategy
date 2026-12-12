# sim-strategy: add this repository's CI runners to this PC, next to
# sim-core's and Legion's.
# Run it in PowerShell **as administrator**:
#
#   powershell -ExecutionPolicy Bypass -File .\setup-ci-runner.ps1
#
# GitHub ties each runner to one repository (on a personal account), so
# sim-strategy gets its own runners. They live in their own folders and never
# touch sim-core's or Legion's:
#   * strategy-windows: on Windows, $WindowsRunners of them. They do the heavy
#     work: the whole workspace, clippy, tests and the batch benchmark.
#   * strategy-linux:   in WSL (Ubuntu 24.04), $LinuxRunners of them, for the
#     light jobs: formatting, cargo-deny, the headless tests on Linux, the
#     "CI passed" gate and release-please.
# They start when Windows boots, without anyone logging in
# (start-runners-at-boot.ps1, which must sit next to this script).
#
# Safe to run again: finished steps are skipped and existing runners are kept.
# Run it again with a bigger number to add runners, e.g. -WindowsRunners 2.
param(
    [int]$WindowsRunners = 1,
    [int]$LinuxRunners = 1
)

# Windows PowerShell treats anything a program prints on stderr as an error
# when this is 'Stop', so programs are checked by their exit code instead.
$ErrorActionPreference = 'Continue'

$Repo = 'esuna114-ety/sim-strategy'
$RepoUrl = "https://github.com/$Repo"
$Distro = 'Ubuntu-24.04'
$WinRoot = 'C:\actions-runner'
$RustVersion = '1.97'   # keep in step with rust-toolchain.toml

function Step($text) { Write-Host "`n==> $text" -ForegroundColor Cyan }
function Done($text) { Write-Host "    $text" -ForegroundColor Green }
function Have($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw 'Run this in PowerShell opened with "Run as administrator".' }
if ($WindowsRunners -lt 1 -or $LinuxRunners -lt 1) { throw 'Use at least one runner of each kind.' }

# --- 1. WSL (already there from sim-core's setup) ------------------------
Step 'WSL and Ubuntu 24.04'
$distros = (wsl.exe --list --quiet 2>$null) -replace "`0", '' | Where-Object { $_ -ne '' }
if ($distros -notcontains $Distro) {
    wsl.exe --install -d $Distro --no-launch
    if ($LASTEXITCODE -ne 0) { throw 'wsl --install failed (see above).' }
    $distros = (wsl.exe --list --quiet 2>$null) -replace "`0", '' | Where-Object { $_ -ne '' }
    if ($distros -notcontains $Distro) {
        Write-Host "`nWindows needs a restart to finish installing WSL." -ForegroundColor Yellow
        Write-Host 'Restart, then run this script again.' -ForegroundColor Yellow
        exit 0
    }
}
$wslconfig = Join-Path $env:USERPROFILE '.wslconfig'
if (-not (Test-Path $wslconfig) -or -not (Select-String -Path $wslconfig -Pattern 'vmIdleTimeout' -Quiet)) {
    Add-Content -Path $wslconfig -Value "`n[wsl2]`nvmIdleTimeout=-1"
}
Done "$Distro is installed and stays up while you are logged in"

# --- 2. Windows build tools (already there from sim-core's setup) -------
Step 'Build tools for Windows (Visual C++ build tools, Rust, Git)'
if (-not (Have 'winget')) { throw 'winget is missing: install "App Installer" from the Microsoft Store.' }
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = $null
if (Test-Path $vswhere) {
    $vs = & $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
}
if (-not $vs) {
    winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --silent --accept-package-agreements `
        --accept-source-agreements --override '--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
}
if (-not (Have 'rustup')) {
    winget install --id Rustlang.Rustup --exact --silent --accept-package-agreements --accept-source-agreements
}
foreach ($id in 'Git.Git', 'Microsoft.PowerShell') {
    $found = winget list --id $id --exact --accept-source-agreements 2>$null | Select-String $id -Quiet
    if (-not $found) {
        winget install --id $id --exact --silent --accept-package-agreements --accept-source-agreements
    }
}
$env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
Done 'Build tools ready'

Step 'Power: no sleep while plugged in'
powercfg /change standby-timeout-ac 0
powercfg /change hibernate-timeout-ac 0
Done 'The PC stays awake on the charger; on battery it sleeps as before'

# --- 3. A registration token for sim-strategy --------------------------------
Step 'Registration token'
$token = $null
if (Have 'gh') {
    $null = cmd /c "gh auth status >nul 2>&1"
    if ($LASTEXITCODE -eq 0) {
        $token = cmd /c "gh api -X POST repos/$Repo/actions/runners/registration-token --jq .token 2>nul"
    }
}
if (-not $token) {
    Write-Host "Open $RepoUrl/settings/actions/runners/new?arch=x64&os=win" -ForegroundColor Yellow
    Write-Host 'and copy the token after "--token" in the Configure section (it is valid for one hour).'
    Write-Host '(The sim-strategy page: a sim-core or Legion token does not work here.)'
    $token = Read-Host 'Token'
}
if (-not $token) { throw 'No token.' }
Done 'Got a token'

$latest = Invoke-RestMethod 'https://api.github.com/repos/actions/runner/releases/latest' -ErrorAction Stop
$version = $latest.tag_name.TrimStart('v')

# --- 4. Windows runners ------------------------------------------------------
Step "Windows runner(s) (actions runner $version)"
$trigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0 -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -Hidden
$zip = $null
for ($i = 1; $i -le $WindowsRunners; $i++) {
    $suffix = if ($i -eq 1) { '' } else { "-$i" }
    $dir = "$WinRoot\sim-strategy$suffix"
    $name = "$env:COMPUTERNAME-strategy-windows$suffix"
    if (-not (Test-Path "$dir\.runner")) {
        if (-not $zip) {
            $zip = Join-Path $env:TEMP "actions-runner-win-x64-$version.zip"
            Invoke-WebRequest "https://github.com/actions/runner/releases/download/v$version/actions-runner-win-x64-$version.zip" -OutFile $zip -ErrorAction Stop
        }
        New-Item -ItemType Directory -Force -Path $dir -ErrorAction Stop | Out-Null
        Expand-Archive -Path $zip -DestinationPath $dir -Force -ErrorAction Stop
        Push-Location $dir
        .\config.cmd --unattended --url $RepoUrl --token $token --name $name `
            --labels strategy-windows --work _work --replace
        $configured = $LASTEXITCODE
        Pop-Location
        if ($configured -ne 0) { throw "Registering $name failed (see above). An old token? Get a new one and run again." }
    }
    # Runs as you, at log-on, in the background (Rust and the C++ build tools
    # are installed for your account).
    $task = "sim-strategy CI runner (Windows$suffix)"
    $action = New-ScheduledTaskAction -Execute "$dir\run.cmd" -WorkingDirectory $dir
    Register-ScheduledTask -TaskName $task -Action $action -Trigger $trigger `
        -Settings $settings -RunLevel Limited -Force -ErrorAction Stop | Out-Null
    Start-ScheduledTask -TaskName $task
    Done "$name registered and started"
}

# --- 5. Linux runners in WSL -------------------------------------------------
Step 'Linux runner(s) in WSL'
$linux = @"
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
grep -q '^systemd=true' /etc/wsl.conf 2>/dev/null || printf '[boot]\nsystemd=true\n' >> /etc/wsl.conf
# Only what the light jobs need. Other projects' scripts may have installed more.
apt-get update -qq
apt-get install -y -qq curl git build-essential pkg-config sudo ca-certificates jq gh >/dev/null
id runner >/dev/null 2>&1 || useradd -m -s /bin/bash runner
echo 'runner ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/runner
chmod 440 /etc/sudoers.d/runner
# The CI toolchain, once (other projects' runners share this user and it).
sudo -u runner -H bash -c "command -v ~/.cargo/bin/rustup >/dev/null || curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none; ~/.cargo/bin/rustup toolchain install $RustVersion --profile minimal -c rustfmt,clippy"
for i in `$(seq 1 $LinuxRunners); do
  if [ "`$i" = 1 ]; then dir=/home/runner/sim-strategy-runner; name=$($env:COMPUTERNAME)-strategy-wsl
  else dir=/home/runner/sim-strategy-runner-`$i; name=$($env:COMPUTERNAME)-strategy-wsl-`$i; fi
  if [ ! -f "`$dir/.runner" ]; then
    mkdir -p "`$dir" && cd "`$dir"
    curl -fsSL -o runner.tgz https://github.com/actions/runner/releases/download/v$version/actions-runner-linux-x64-$version.tar.gz
    tar xzf runner.tgz && rm runner.tgz
    chown -R runner:runner "`$dir"
    ./bin/installdependencies.sh >/dev/null
    sudo -u runner ./config.sh --unattended --url $RepoUrl --token $token --name "`$name" --labels strategy-linux --work _work --replace
    ./svc.sh install runner
  fi
  chown -R runner:runner "`$dir"
  # Start it now (and on every later boot): installing alone leaves it offline.
  unit=`$(cat "`$dir/.service" 2>/dev/null || true)
  if [ -n "`$unit" ] && [ -d /run/systemd/system ]; then systemctl enable --now "`$unit" >/dev/null; fi
done
"@
$linux = $linux -replace "`r", ''
# Run it from a file: Windows PowerShell mangles quotes in long arguments.
$sh = "$WinRoot\setup-strategy-linux.sh"
New-Item -ItemType Directory -Force -Path $WinRoot | Out-Null
[IO.File]::WriteAllText($sh, $linux, (New-Object Text.UTF8Encoding $false))
wsl.exe -d $Distro -u root -- bash /mnt/c/actions-runner/setup-strategy-linux.sh
$ok = $LASTEXITCODE
Remove-Item $sh -Force   # it held the registration token
if ($ok -ne 0) { throw 'Setting up the Linux runner failed (see above).' }
# Restart WSL so systemd starts, but only if it isn't running yet: a restart
# would cancel the jobs sim-core's and Legion's runners may be running.
$init = (wsl.exe -d $Distro -u root -- ps -p 1 -o comm=) -join ''
if ($init.Trim() -ne 'systemd') {
    wsl.exe --shutdown
    Start-Sleep -Seconds 3
}
wsl.exe -d $Distro -u root -- bash -c 'for d in /home/runner/sim-strategy-runner /home/runner/sim-strategy-runner-*; do [ -f "$d/.service" ] && systemctl enable --now "$(cat "$d/.service")" && systemctl is-active "$(cat "$d/.service")"; done; true'
Done "$LinuxRunners Linux runner(s) registered and started"

Step 'Start the runners at boot, without logging in'
$boot = Join-Path $PSScriptRoot 'start-runners-at-boot.ps1'
if (Test-Path $boot) {
    & $boot
} else {
    Write-Host "start-runners-at-boot.ps1 isn't next to this script: copy it here and run it too," -ForegroundColor Yellow
    Write-Host 'or the runners only start when you log in.' -ForegroundColor Yellow
}

Step 'Finished'
Write-Host "Check $RepoUrl/settings/actions/runners: the sim-strategy runners should say Idle." -ForegroundColor Green
Write-Host 'Then tell Claude, so the first pull request can run its CI.'

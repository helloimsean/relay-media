# Windows PowerShell 5.1. Only the interactive mode can install software.
[CmdletBinding()]
param([switch]$CheckOnly, [switch]$BuildOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
$toolchain = 'stable-x86_64-pc-windows-msvc'
$vsInstaller = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer'
$vswhere = Join-Path $vsInstaller 'vswhere.exe'
$packages = [ordered]@{
    'Microsoft.VisualStudio.2022.BuildTools' = 'Microsoft C++ Build Tools and Windows SDK'
    'Rustlang.Rustup' = 'Rust and Cargo'
    'Gyan.FFmpeg' = 'FFmpeg and FFprobe'
    'yt-dlp.yt-dlp' = 'yt-dlp'
}

function Update-SessionPath {
    # WinGet and rustup can change PATH while this window is open.
    $cargoHome = $env:CARGO_HOME
    if (!$cargoHome) { $cargoHome = Join-Path $env:USERPROFILE '.cargo' }
    $entries = @(
        (Join-Path $cargoHome 'bin')
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links')
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps')
        $env:Path
        [Environment]::GetEnvironmentVariable('Path', 'Machine')
        [Environment]::GetEnvironmentVariable('Path', 'User')
    )
    $env:Path = (($entries -split ';') | Where-Object { $_ } | Select-Object -Unique) -join ';'
}

function Find-Program([string]$Name) {
    $command = Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { return $command.Source }
}

function Test-MediaTool([string]$Name, [string]$Flag) {
    $exe = Join-Path $dist $Name
    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { $exe = Find-Program $Name }
    if (!$exe) { return $false }
    & $exe $Flag > $null
    if ($LASTEXITCODE -ne 0) { throw "$Name exists but did not start correctly. Repair or remove the broken copy at $exe, then retry." }
    return $true
}

function Test-BuildTools {
    if (!(Test-Path -LiteralPath $vswhere)) { return $false }
    $vc = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vc) { return $false }
    $sdk = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' -Name KitsRoot10 -ErrorAction SilentlyContinue
    if (!$sdk) { return $false }
    foreach ($version in Get-ChildItem -LiteralPath (Join-Path $sdk 'Lib') -Directory -ErrorAction SilentlyContinue) {
        if ((Test-Path -LiteralPath (Join-Path $version.FullName 'um\x64\kernel32.lib')) -and
            (Test-Path -LiteralPath (Join-Path $version.FullName 'ucrt\x64\ucrt.lib'))) { return $true }
    }
    return $false
}

function Test-Rust {
    $rustup = Find-Program 'rustup.exe'
    if (!$rustup) { return $false }
    $installed = & $rustup toolchain list
    if (!($installed -match "^$toolchain(\s|$)")) { return $false }
    $version = & $rustup run $toolchain rustc --version
    if ($version -notmatch '^rustc (\d+\.\d+\.\d+)' -or [version]$Matches[1] -lt [version]'1.92.0') { return $false }
    & $rustup run $toolchain cargo --version > $null
    return $LASTEXITCODE -eq 0
}

function Get-Missing {
    $checks = [ordered]@{
        'Microsoft.VisualStudio.2022.BuildTools' = (Test-BuildTools)
        'Rustlang.Rustup' = (Test-Rust)
        'Gyan.FFmpeg' = ((Test-MediaTool 'ffmpeg.exe' '-version') -and (Test-MediaTool 'ffprobe.exe' '-version'))
        'yt-dlp.yt-dlp' = (Test-MediaTool 'yt-dlp.exe' '--version')
    }
    foreach ($id in $checks.Keys) {
        if ($checks[$id]) { Write-Host "  Ready     $($packages[$id])" -ForegroundColor Green }
        else {
            Write-Host "  Needed    $($packages[$id])" -ForegroundColor Yellow
            $id
        }
    }
}

function Install-Tool([string]$Id) {
    Write-Host "Installing $($packages[$Id])..."
    if ($Id -eq 'Rustlang.Rustup' -and (Find-Program 'rustup.exe')) {
        & (Find-Program 'rustup.exe') toolchain install $toolchain --profile minimal --component cargo
    } else {
        $winget = Find-Program 'winget.exe'
        if (!$winget) {
            Start-Process 'ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1'
            throw 'Install or update App Installer in Microsoft Store, then double-click Setup.bat again.'
        }
        $options = @('install','--exact','--id',$Id,'--source','winget','--accept-source-agreements','--accept-package-agreements','--disable-interactivity')
        if ($Id -eq 'Microsoft.VisualStudio.2022.BuildTools') {
            $workload = '--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --norestart'
            # WinGet will not add a workload to an already installed instance.
            if (Test-Path -LiteralPath $vswhere) {
                $instance = & $vswhere -latest -products Microsoft.VisualStudio.Product.BuildTools -version '[17.0,18.0)' -property installationPath
                if ($instance) {
                    $arguments = 'modify --installPath "' + $instance + '" ' + $workload
                    $process = Start-Process (Join-Path $vsInstaller 'setup.exe') -WorkingDirectory $env:TEMP -ArgumentList $arguments -Verb RunAs -Wait -PassThru
                    if ($process.ExitCode -eq 3010) { throw 'Restart Windows, then run Setup.bat again.' }
                    if ($process.ExitCode -ne 0) { throw "Visual Studio Installer stopped with code $($process.ExitCode)." }
                    return
                }
            }
            $options += @('--override',"--wait $workload")
        } elseif ($Id -eq 'Rustlang.Rustup') {
            $options += @('--override',"-y --profile minimal --default-toolchain $toolchain")
        } else {
            $options += @('--scope','user','--silent')
        }
        & $winget @options
    }
    if ($LASTEXITCODE -ne 0) { throw "Installation of $($packages[$Id]) stopped (code $LASTEXITCODE). Check the installer message above, then run Setup.bat again." }
    Update-SessionPath
}

try {
    Write-Host 'Relay Media  |  Windows setup' -ForegroundColor Cyan
    Set-Location -LiteralPath $root
    foreach ($file in 'Cargo.toml','Cargo.lock','src\main.rs') {
        if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw 'Extract the entire ZIP before running Setup.bat.' }
    }
    if ([Environment]::GetEnvironmentVariable('PROCESSOR_ARCHITECTURE','Machine') -ne 'AMD64' -and
        $env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -and $env:PROCESSOR_ARCHITEW6432 -ne 'AMD64') {
        throw 'This setup requires 64-bit Windows on an Intel or AMD processor.'
    }
    Update-SessionPath
    Write-Host '[1/3] Checking this PC...'
    $missing = @(Get-Missing)
    if ($missing.Count) {
        if ($CheckOnly -or $BuildOnly) { throw 'Missing prerequisites. Double-click Setup.bat to install them.' }
        Write-Host 'Setup will install the listed missing tools and accept their package agreements.'
        Write-Host 'The build tools can take several GB. Windows may ask for administrator approval.'
        if ((Read-Host 'Install and build Relay? Type Y and press Enter') -ne 'Y') { throw 'Setup cancelled.' }
        foreach ($id in $missing) { Install-Tool $id }
        Update-SessionPath
        if (@(Get-Missing).Count) { throw 'Some tools are still missing. Restart Windows and run Setup.bat again.' }
    }
    if ($CheckOnly) { Write-Host 'All prerequisites are ready.'; exit 0 }

    Write-Host '[2/3] Building Relay. The first build can take several minutes...'
    $env:CARGO_TARGET_DIR = Join-Path $root 'target'
    & (Find-Program 'rustup.exe') run $toolchain cargo build --release --locked --target x86_64-pc-windows-msvc --jobs 4
    if ($LASTEXITCODE -ne 0) { throw 'Build failed. Check your internet connection and free space, then retry. The previous app was left in place.' }

    Write-Host '[3/3] Preparing the app...'
    $null = [IO.Directory]::CreateDirectory($dist)
    $app = Join-Path $dist 'relay-media.exe'
    $built = Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc\release\relay-media.exe'
    try { Copy-Item -LiteralPath $built -Destination $app -Force }
    catch { throw 'Could not copy Relay. Close Relay, including its tray icon, and try again.' }
    Write-Host "Ready: $app" -ForegroundColor Green
    if (!$BuildOnly) {
        try {
            $desktop = [Environment]::GetFolderPath('DesktopDirectory')
            $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $desktop 'Relay Media.lnk'))
            $shortcut.TargetPath = $app
            $shortcut.WorkingDirectory = $dist
            $shortcut.Save()
        } catch { Write-Warning 'Could not create the desktop shortcut. You can open Relay from the dist folder.' }
        Start-Process -FilePath $app -WorkingDirectory $dist
    }
    exit 0
} catch {
    Write-Host "Setup stopped: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}

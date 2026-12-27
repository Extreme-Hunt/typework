# Builds the Windows installer: dist\typework-<version>-windows-x64.msi
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
#
# Needs Rust, and gcc and windres of MSYS2 (mingw-w64-x86_64-gcc) on PATH, and:
#   dotnet tool install --global wix --version 5.0.2
#   wix extension add -g WixToolset.UI.wixext/5.0.2 WixToolset.Util.wixext/5.0.2
#   cargo install cargo-about --locked --features cli
#
# -Name, -UpgradeCode and -Version are for packaging\windows\test-installer.ps1.
param(
    [string]$Name = 'Typework',
    [string]$UpgradeCode = '21E3C4E5-A0CC-4748-91BB-94248F9993CA',
    [string]$Version,
    [string]$Out
)
$ErrorActionPreference = 'Stop'

$root = Split-Path (Split-Path $PSScriptRoot)
# A folder of its own, because other options than those of a usual build would make that one start over.
$target = Join-Path $root 'target\packaged'
$files = Join-Path $target 'installer'

function Stop-WithMessage($text) {
    Write-Host "error: $text" -ForegroundColor Red
    exit 1
}

foreach ($tool in 'cargo', 'gcc', 'windres', 'wix', 'cargo-about') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Stop-WithMessage "$tool is not on PATH. See the top of this script."
    }
}

Push-Location $root
try {
    if (-not $Version) {
        $Version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    }
    # Windows Installer compares three numbers.
    if ($Version -notmatch '^\d{1,3}\.\d{1,3}\.\d{1,5}$') { Stop-WithMessage "The version $Version isn't like 1.2.3." }
    if (-not $Out) { $Out = Join-Path $root "dist\typework-$Version-windows-x64.msi" }

    # Rust puts the paths of source files in the program, and with them your Windows user name.
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$HOME=~"
    try { cargo build --release --locked --target-dir $target }
    finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
    if ($LASTEXITCODE -ne 0) { Stop-WithMessage 'The build failed.' }
    $program = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Join-Path $target 'release\typework.exe')))
    foreach ($path in $HOME, $HOME.Replace('\', '/')) {
        if ($program.IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            Stop-WithMessage "The program contains $path."
        }
    }

    New-Item -ItemType Directory -Force $files, (Split-Path $Out) | Out-Null
    Copy-Item (Join-Path $target 'release\typework.exe') (Join-Path $files 'Typework.exe') -Force

    $licences = Join-Path $files 'Licences.html'
    & (Join-Path $root 'packaging\licences\collect.ps1') -Out $licences

    wix build packaging\windows\typework.wxs -arch x64 -pdbtype none `
        -ext WixToolset.UI.wixext/5.0.2 -ext WixToolset.Util.wixext/5.0.2 `
        -d "Name=$Name" -d "UpgradeCode=$UpgradeCode" -d "Version=$Version" -d "Root=$root" -d "Files=$files" `
        -o $Out
    if ($LASTEXITCODE -ne 0) { Stop-WithMessage 'Building the installer failed.' }
}
finally { Pop-Location }

Write-Host "Built $Out"

# Installs, updates and removes the Windows installer for real, under another name and in another folder,
# so your own Typework isn't touched. A Typework window opens for a few seconds.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\test-installer.ps1
$ErrorActionPreference = 'Stop'

$name = 'Typework Installer Test'
$code = 'AB3AF548-0EEA-4915-ADA5-135FB1201315'
$folder = Join-Path $env:LOCALAPPDATA "Programs\$name"
$exe = Join-Path $folder 'Typework.exe'
$shortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$name.lnk"
$work = Join-Path ([IO.Path]::GetTempPath()) "typework-installer-$([Guid]::NewGuid().ToString('N'))"
$shell = (Get-Process -Id $PID).Path
$failed = $false

function Test-That($what, $ok) {
    if ($ok) { Write-Host "ok    $what" } else { Write-Host "WRONG $what" -ForegroundColor Red; $script:failed = $true }
}
function New-Installer($version) {
    $out = Join-Path $work "$version.msi"
    & $shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'package.ps1') `
        -Name $name -UpgradeCode $code -Version $version -Out $out | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "Building installer $version failed." }
    $out
}
function Invoke-Installer($arguments) {
    (Start-Process msiexec.exe -ArgumentList "$arguments /qn /norestart" -PassThru -Wait).ExitCode
}
function Get-Installed {
    # Windows keeps 64-bit programs of one user in the list of the whole computer.
    $lists = 'HKCU:', 'HKLM:' | ForEach-Object { "$_\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" }
    @(Get-ItemProperty $lists -ErrorAction SilentlyContinue |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq $name })
}
function Test-Clean { -not ((Test-Path $folder) -or (Test-Path $shortcut) -or (Get-Installed)) }

if (-not (Test-Clean)) { throw "Something of '$name' is still here from an earlier run. Remove it first." }
# The installer refuses to run then, also this one.
if (Get-Process Typework -ErrorAction SilentlyContinue) { throw 'Close Typework first.' }
New-Item -ItemType Directory $work | Out-Null
$open = $null
try {
    $old = New-Installer '0.0.1'
    $new = New-Installer '0.0.2'
    $right = (Get-FileHash (Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'target\packaged\installer\Typework.exe')).Hash

    Test-That 'installs without an administrator' ((Invoke-Installer "/i `"$old`"") -eq 0)
    Test-That 'all files are there' ((Get-FileHash $exe).Hash -eq $right -and (Test-Path "$folder\Licences.html"))
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    Test-That 'the Start menu entry opens it' ((Test-Path $shortcut) -and $link.TargetPath -eq $exe)
    Test-That 'listed once, as 0.0.1' ("$((Get-Installed).DisplayVersion)" -eq '0.0.1')

    # With its own folder, so your texts aren't touched.
    $start = New-Object Diagnostics.ProcessStartInfo $exe
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['TYPEWORK_DIR'] = $work
    $open = [Diagnostics.Process]::Start($start)
    Start-Sleep 3
    Test-That 'it starts' (-not $open.HasExited -and (Test-Path "$work\typework.log"))
    Test-That 'refuses an update while Typework is open' ((Invoke-Installer "/i `"$new`"") -eq 1603)
    $null = $open.CloseMainWindow()
    Test-That 'it closes' ($open.WaitForExit(10000) -and $open.ExitCode -eq 0)

    Test-That 'updates' ((Invoke-Installer "/i `"$new`"") -eq 0)
    Test-That 'listed once, as 0.0.2' ("$((Get-Installed).DisplayVersion)" -eq '0.0.2')
    Test-That 'works after the update' ((Get-FileHash $exe).Hash -eq $right)
    Test-That 'refuses an older version' ((Invoke-Installer "/i `"$old`"") -eq 1603)
    Test-That 'and leaves the newer one' ("$((Get-Installed).DisplayVersion)" -eq '0.0.2' -and (Test-Path $exe))

    Test-That 'removes' ((Invoke-Installer "/x `"$new`"") -eq 0)
    Test-That 'and leaves nothing behind' (Test-Clean)
}
finally {
    if ($open -and -not $open.HasExited) { $open.Kill(); $open.WaitForExit() }
    foreach ($entry in Get-Installed) { $null = Invoke-Installer "/x $($entry.PSChildName)" }
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed) { exit 1 }

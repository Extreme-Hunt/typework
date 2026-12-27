# Writes the page with the licences of everything in the program.
#
#   packaging\licences\collect.ps1 -Out Licences.html
#
# Needs cargo-about: cargo install cargo-about --locked --features cli
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'

$root = Split-Path (Split-Path $PSScriptRoot)
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
Push-Location $root
try {
    cargo about generate --locked --fail --target x86_64-pc-windows-gnu -c packaging/licences/about.toml -o $Out packaging/licences/page.hbs
    if ($LASTEXITCODE -ne 0) { throw 'Collecting the licences failed.' }
    $utf8 = New-Object Text.UTF8Encoding $false
    $text = [IO.File]::ReadAllText($Out, $utf8)
    # What cargo-about can't find: fonts inside the program or a crate, with a licence of their own.
    $files = @{
        '@NUNITO@' = 'assets/OFL.txt'
        '@HACK@' = 'packaging/licences/Hack.txt'
        '@EMOJIICONS@' = 'packaging/licences/EmojiIcons.txt'
    }
    foreach ($mark in $files.Keys) {
        if (-not $text.Contains($mark)) { throw "page.hbs has no $mark." }
        $licence = [IO.File]::ReadAllText((Join-Path $root $files[$mark]), $utf8)
        $text = $text.Replace($mark, [Net.WebUtility]::HtmlEncode($licence))
    }
    [IO.File]::WriteAllText($Out, $text, $utf8)
}
finally { Pop-Location }

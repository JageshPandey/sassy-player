# Publishes a new version of Sassy Player. See docs/updates.md.
#
#   tools/release/release.ps1                      asks for everything it needs
#   tools/release/release.ps1 -Version 3.11.0      skips the version question
#   tools/release/release.ps1 -NoPublish           builds and signs, sends nothing
[CmdletBinding()]
param([string]$Version, [switch]$NoPublish, [switch]$Yes)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$repository = 'JageshPandey/sassy-player'
. (Join-Path $PSScriptRoot 'signing.ps1')

function Step([string]$text) { Write-Host "`n== $text" -ForegroundColor Red }

function Run([string]$program) {
    & $program @args
    if ($LASTEXITCODE -ne 0) { throw "This step failed: $program $args" }
}

Push-Location -LiteralPath $root
$path = $env:PATH
try {
    Step 'Getting ready'
    foreach ($tool in 'git', 'cargo', 'node', 'python', 'gh') {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "Please install $tool first." }
    }
    $key = Open-UpdateKey
    if (-not $NoPublish) {
        Run gh auth status
        if ((git branch --show-current) -ne 'main') { throw 'Switch to the main branch first.' }
        Run git fetch --tags --quiet origin
        if ([int](git rev-list --count 'HEAD..origin/main')) {
            throw 'GitHub has newer code. Run "git pull" first.'
        }
    }

    $manifest = Join-Path $root 'Cargo.toml'
    $text = [IO.File]::ReadAllText($manifest)
    $current = [regex]::Match($text, '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
    if (-not $Version) {
        $number = [version]$current
        $next = "$($number.Major).$($number.Minor).$($number.Build + 1)"
        $Version = Read-Host "The version is $current now. New version (press Enter for $next)"
        if (-not $Version) { $Version = $next }
    }
    if ($Version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
        throw "A version has three numbers, like 3.11.0. You typed: $Version"
    }
    if ([version]$Version -lt [version]$current) { throw "$Version is older than $current." }
    if (git tag --list "v$Version") { throw "Version $Version is already published." }

    $notes = Join-Path $root "docs/releases/v$Version.md"
    if (-not (Test-Path -LiteralPath $notes)) {
        Write-Host 'What is new? Write one change per line. Press Enter on an empty line to finish.'
        $changes = while ($line = Read-Host '-') { "- $line" }
        if (-not $changes) { throw 'Write at least one change, so people know what is new.' }
        [IO.File]::WriteAllText($notes, "# Sassy Player $Version`n`n$($changes -join "`n")`n")
    }
    if ($Version -ne $current) {
        $text = [regex]::new('(?m)^version = "\d+\.\d+\.\d+"').Replace($text, "version = `"$Version`"", 1)
        [IO.File]::WriteAllText($manifest, $text)
        Run cargo update --workspace --quiet
    }

    Step 'Checking the code (a few minutes)'
    $engine = Join-Path $root 'vendor/native/mpv/windows-x64'
    if (-not (Test-Path -LiteralPath (Join-Path $engine 'libmpv-2.dll'))) {
        & (Join-Path $root 'apps/desktop/scripts/restore-windows-mpv.ps1')
    }
    $env:PATH = "$engine;$path"
    Run cargo fmt --all '--' --check
    Run node apps/desktop/scripts/verify-release.mjs
    Run python -X utf8 apps/desktop/scripts/verify-locales.py
    Run cargo clippy --locked --workspace --all-targets '--' -D warnings
    Run cargo test --locked --workspace

    Step 'Building the installer (a few minutes)'
    $packages = & (Join-Path $root 'apps/desktop/scripts/build-windows.ps1') |
        Where-Object { $_ -is [IO.FileInfo] } | ForEach-Object FullName
    if (@($packages).Count -ne 2) { throw 'The build did not make both packages.' }

    Step 'Signing'
    $files = foreach ($package in $packages) { $package; Write-UpdateSignature $key $package }
    $files | ForEach-Object { Write-Host "  $(Split-Path $_ -Leaf)" }
    if ($NoPublish) {
        Write-Host "`nReady, but nothing was sent. The files are in target/release/bundle/nsis."
        return
    }

    Step "Publishing $Version"
    Run git add --all
    Run git status --short
    if (-not $Yes -and (Read-Host "Send version $Version to everyone? Type yes") -ne 'yes') {
        throw 'Stopped. Nothing was sent.'
    }
    if (git status --porcelain) { Run git commit --quiet -m "Release $Version" }
    Run git push --quiet origin main
    Run gh release create "v$Version" @files --repo $repository --target (git rev-parse HEAD) --title "Sassy Player $Version" --notes-file $notes --latest
    Run git fetch --tags --quiet origin
    Write-Host "`nDone. Sassy Player $Version is live, and the app will tell people about it." -ForegroundColor Green
    Write-Host "https://github.com/$repository/releases/tag/v$Version"
} finally {
    if ($key) { $key.Dispose() }
    $env:PATH = $path
    Pop-Location
}

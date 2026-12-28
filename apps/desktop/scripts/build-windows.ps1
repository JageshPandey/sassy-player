[CmdletBinding()]
param([string]$Makensis, [switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$desktop = Join-Path $root 'apps/desktop'
$source = Join-Path $desktop 'native'
$mpv = Join-Path $root 'vendor/native/mpv/windows-x64'
$manifest = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
$version = [regex]::Match($manifest, '(?m)^version = "([0-9.]+)"').Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Invalid version $version" }

if (-not $Makensis) {
    $command = Get-Command makensis -ErrorAction SilentlyContinue
    $Makensis = @(
        $command.Source
        (Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'NSIS/makensis.exe')
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (-not $Makensis) { throw 'Install NSIS or pass its makensis.exe path with -Makensis.' }

Push-Location -LiteralPath $root
try {
    $packManifest = Join-Path $root 'tools/windows-mpv-pack/Cargo.toml'
    $target = if ($env:CARGO_TARGET_DIR) { (New-Item -ItemType Directory -Force -Path $env:CARGO_TARGET_DIR).FullName } else { Join-Path $root 'target' }
    $packRoot = Join-Path $target 'windows-mpv-pack'
    $engine = Join-Path (New-Item -ItemType Directory -Force -Path (Join-Path $target 'windows-setup')).FullName 'engine.exe'
    $providerRoot = Join-Path $target 'windows-thumbnail-provider'
    $previewRoot = Join-Path $target 'windows-plugin-preview'
    $rustflags = $env:RUSTFLAGS
    $encodedRustflags = $env:CARGO_ENCODED_RUSTFLAGS
    $staticCrt = '-Ctarget-feature=+crt-static'
    try {
        # An installed player must start on Windows without a separate Visual C++ runtime.
        if ($null -ne $encodedRustflags) {
            $env:CARGO_ENCODED_RUSTFLAGS = if ($encodedRustflags) {
                $encodedRustflags + [char]0x1F + $staticCrt
            } else {
                $staticCrt
            }
        } else {
            $env:RUSTFLAGS = "$rustflags $staticCrt".Trim()
        }
        if (-not $SkipBuild) {
            cargo --config "$PSScriptRoot/windows-release.toml" build --locked --release -p sassy-player --bin sassy-player -p sassy-control --bin sassy-mcp
            if ($LASTEXITCODE -ne 0) { throw "Cargo build failed with exit code $LASTEXITCODE" }
        }
        cargo build --locked --release --bins --manifest-path $packManifest --target-dir $packRoot
        if ($LASTEXITCODE -ne 0) { throw "Failed to build the libmpv packaging tools" }
        # The test probe and its media files never ship in either Windows package.
        cargo build --locked --release --lib --manifest-path tools/windows-thumbnail-provider/Cargo.toml --target-dir $providerRoot
        if ($LASTEXITCODE -ne 0) { throw "Failed to build the Explorer thumbnail provider" }
        cargo build --locked --release --lib --manifest-path tools/windows-plugin-preview/Cargo.toml --target-dir $previewRoot
        if ($LASTEXITCODE -ne 0) { throw "Failed to build the Explorer plugin preview handler" }
    } finally {
        $env:RUSTFLAGS = $rustflags
        $env:CARGO_ENCODED_RUSTFLAGS = $encodedRustflags
    }
    $app = Join-Path $target 'release/sassy-player.exe'
    $mcp = Join-Path $target 'release/sassy-mcp.exe'
    $control = Get-Content -Raw -LiteralPath (Join-Path $root 'crates/sassy-control/Cargo.toml')
    $bridge = [regex]::Match($control, '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
    if (!$bridge) { throw 'Missing standalone MCP bridge version.' }
    $bridgeHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $mcp).Hash
    $provider = Join-Path $providerRoot 'release/sassy_thumbnail.dll'
    $providerHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $provider).Hash
    $preview = Join-Path $previewRoot 'release/sassy_plugin_preview.dll'
    $previewHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $preview).Hash
    $bundle = (New-Item -ItemType Directory -Force -Path (Join-Path $target 'release/bundle/nsis')).FullName
    $installer = Join-Path $bundle "SassyPlayer_$($version)_x64-setup.exe"

    # Generate both registration lists from the Rust media catalog.
    $catalog = Get-Content -Raw -LiteralPath (Join-Path $source 'src/media_paths/extensions.rs')
    $list = [regex]::Match($catalog, '(?s)const SUPPORTED_MEDIA_EXTENSIONS:[^=]+=\s*&\[(?<exts>.*?)\];')
    $extensions = [regex]::Matches($list.Groups['exts'].Value, '"([a-z0-9-]+)"') |
        ForEach-Object { $_.Groups[1].Value }
    if (-not $extensions) { throw 'Unable to read the Sassy Player media extension catalog.' }
    $associations = Join-Path $bundle 'media-associations.nsh'
    # Each type has its own file class and icon. native/build.rs numbers the icons the same way.
    $icon = 101
    $formats = $extensions | ForEach-Object {
        '"{0}" "{1}" "{2}" "{3}"' -f $_, $_.Replace('-', ''), $_.ToUpperInvariant(), $icon++
    }
    $lines = @('!macro RegisterMediaExtensions')
    $lines += $formats | ForEach-Object { "    !insertmacro RegisterMediaExtension $_" }
    $lines += '!macroend'
    $lines += '!macro UnregisterMediaExtensions'
    $lines += $formats | ForEach-Object { "    !insertmacro UnregisterMediaExtension $_" }
    $lines += '!macroend'
    $lines | Set-Content -LiteralPath $associations -Encoding ascii

    $runtime = Get-Item -LiteralPath (Join-Path $mpv 'libmpv-2.dll')
    $digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $runtime.FullName).Hash
    $archive = Join-Path $packRoot 'libmpv-2.zst'
    & (Join-Path $packRoot 'release/pack.exe') $runtime.FullName $archive $digest
    if ($LASTEXITCODE -ne 0) { throw "Failed to pack or verify libmpv" }
    $arguments = @(
        "/DPRODUCT_VERSION=$version"
        "/DPLAYER_EXE=$app"
        "/DMCP_EXE=$mcp"
        "/DMCP_VERSION=$bridge"
        "/DMCP_SHA256=$bridgeHash"
        "/DTHUMBNAIL_DLL=$provider"
        "/DTHUMBNAIL_ID=$($providerHash.Substring(0, 16))"
        "/DTHUMBNAIL_SHA256=$providerHash"
        "/DPLUGIN_PREVIEW_DLL=$preview"
        "/DPLUGIN_PREVIEW_ID=$($previewHash.Substring(0, 16))"
        "/DPLUGIN_PREVIEW_SHA256=$previewHash"
        "/DPLUGIN_ICON=$(Join-Path $source 'icons/plugin.ico')"
        "/DMPV_ZST=$archive"
        "/DMPV_UNPACK=$(Join-Path $packRoot 'release/unpack.exe')"
        "/DZSTD_LICENSE=$(Join-Path $root 'tools/windows-mpv-pack/ZSTD-LICENSE')"
        "/DMPV_DLL_SIZE=$($runtime.Length)"
        "/DMPV_DLL_SHA256=$digest"
        "/DPLAYER_LICENSE=$(Join-Path $root 'LICENSE')"
        "/DPLAYER_NOTICE=$(Join-Path $root 'NOTICE')"
        "/DMPV_LGPL3=$(Join-Path $root 'docs/native-deps/LGPL-3.0.txt')"
        "/DMPV_LICENSE=$(Join-Path $mpv 'LICENSE.LGPL')"
        "/DAPP_ICON=$(Join-Path $source 'icons/icon.ico')"
        "/DMEDIA_ASSOCIATIONS=$associations"
        "/DINSTALLER=$engine"
        (Join-Path $PSScriptRoot 'sassy-windows.nsi')
    )
    & $Makensis @arguments
    if ($LASTEXITCODE -ne 0) { throw "NSIS failed with exit code $LASTEXITCODE" }
    # The window people see. It carries the NSIS setup and runs it silently.
    $video = $runtime.Length + (Get-Item -LiteralPath $archive).Length
    $parts = $app, $mcp, $preview | ForEach-Object { (Get-Item -LiteralPath $_).Length }
    $env:SASSY_SETUP_ENGINE = $engine
    $env:SASSY_SETUP_MPV_BYTES = "$($runtime.Length)"
    $env:SASSY_SETUP_BYTES = "$($video + ($parts | Measure-Object -Sum).Sum)"
    $env:RUSTFLAGS = "$rustflags $staticCrt".Trim()
    try {
        cargo --config "$PSScriptRoot/windows-release.toml" build --locked --release -p sassy-setup
        if ($LASTEXITCODE -ne 0) { throw 'Failed to build the setup window' }
    } finally {
        $env:RUSTFLAGS = $rustflags
        Remove-Item Env:SASSY_SETUP_ENGINE, Env:SASSY_SETUP_MPV_BYTES, Env:SASSY_SETUP_BYTES
    }
    Copy-Item -Force -LiteralPath (Join-Path $target 'release/sassy-setup.exe') -Destination $installer
    $lite = Join-Path $bundle "SassyPlayer_${version}_x64-update-$($digest.ToLowerInvariant()).exe"
    $liteArguments = @('/DLITE_UPDATE') + @($arguments | ForEach-Object {
        if ($_ -like '/DINSTALLER=*') { "/DINSTALLER=$lite" } else { $_ }
    })
    & $Makensis @liteArguments
    if ($LASTEXITCODE -ne 0) { throw "NSIS update build failed with exit code $LASTEXITCODE" }
    Get-Item -LiteralPath $installer,$lite
} finally {
    Pop-Location
}

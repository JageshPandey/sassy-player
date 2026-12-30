# Exercise the production NSIS functions under a disposable HKCU namespace.
# Never register real file handlers or COM classes. The DLL payloads are inert.
[CmdletBinding()]
param([string]$Makensis)

$ErrorActionPreference = 'Stop'
if (-not $Makensis) {
    $Makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
    if (-not $Makensis) { $Makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe' }
}
$name = 'SassyPlayerPluginTest-' + [guid]::NewGuid().ToString('N')
$dir = Join-Path ([IO.Path]::GetTempPath()) $name
$key = "HKCU:\Software\$name"
$extension = "$key\Classes\.sassyplugin"
$type = "$key\Classes\SassyPlayer.PluginPackage"
$verb = "$key\Classes\SystemFileAssociations\.sassyplugin\shell\SassyPlayer.Preview"
$handler = '{59E7044C-6E17-484D-A857-788246673621}'
$clsid = "$key\Classes\CLSID\$handler"
$server = "$clsid\InprocServer32"
$icon = (Resolve-Path "$PSScriptRoot\..\native\icons\plugin.ico").Path

function Invoke-PluginFixture($file, $options = '') {
    $process = Start-Process -FilePath "$dir\$file.exe" -WindowStyle Hidden -Wait -PassThru -ArgumentList "/S $options"
    if ($process.ExitCode -ne 0) { throw "NSIS fixture $file failed with exit code $($process.ExitCode)" }
}
function Assert-Registered($path, $expected, $value = '') {
    $actual = (Get-Item -LiteralPath $path).GetValue($value)
    if ($actual -ne $expected) { throw "Unexpected value '$actual' at $path ($value), expected '$expected'" }
}
function Assert-Gone($path) {
    if (Test-Path -LiteralPath $path) { throw "Cleanup left $path behind" }
}
try {
    New-Item -ItemType Directory -Path $dir | Out-Null
    @'
Unicode true
RequestExecutionLevel user
Name "Plugin package fixture"
OutFile "${BUILD}.exe"
InstallDir "$EXEDIR"
!addincludedir "${SCRIPTS}"
!define SP_CLASSES "${SP_PLUGIN_FIXTURE}\Classes"
!define CAPABILITIES "${SP_PLUGIN_FIXTURE}\Capabilities"
!include "MUI2.nsh"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!include "sassy-hash.nsh"
!include /CHARSET=UTF8 "sassy-plugin-shell.nsh"
Section "Install"
  SetRegView 64
  Call InstallPluginPackage
  WriteUninstaller "$INSTDIR\remove.exe"
SectionEnd
Section "Uninstall"
  SetRegView 64
  Call un.RemovePluginPackage
SectionEnd
'@ | Set-Content -LiteralPath "$dir\fixture.nsi" -Encoding ascii
    foreach ($version in 'old', 'new') {
        $file = "$dir\$version.bin"
        Set-Content -LiteralPath $file -Value $version -Encoding ascii
        $hash = (Get-FileHash -LiteralPath $file).Hash
        $arguments = @("/DSP_PLUGIN_FIXTURE=Software\$name", "/DSCRIPTS=$PSScriptRoot", "/DBUILD=$version",
            "/DPLUGIN_PREVIEW_DLL=$file", "/DPLUGIN_PREVIEW_SHA256=$hash", "/DPLUGIN_PREVIEW_ID=$($hash.Substring(0,16))",
            "/DPLUGIN_ICON=$icon")
        & $Makensis /V2 @arguments "$dir\fixture.nsi"
        if ($LASTEXITCODE) { throw 'NSIS plugin package fixture compilation failed' }
    }
    # Version 3.10 registered another file ending. An update takes it away.
    $gone = "$key\Classes\.opplugin"
    New-Item -Path "$gone\OpenWithProgids" -Force | Out-Null
    Set-Item -LiteralPath $gone -Value 'SassyPlayer.PluginPackage'
    New-ItemProperty -LiteralPath "$gone\OpenWithProgids" -Name 'SassyPlayer.PluginPackage' -Value '' | Out-Null
    $goneVerb = "$key\Classes\SystemFileAssociations\.opplugin"
    New-Item -Path "$goneVerb\shell\SassyPlayer.Preview\command" -Force | Out-Null
    Invoke-PluginFixture old
    Assert-Gone $gone
    Assert-Gone $goneVerb
    Assert-Registered $extension 'SassyPlayer.PluginPackage'
    Assert-Registered "$extension\OpenWithProgids" '' 'SassyPlayer.PluginPackage'
    Assert-Registered "$key\Capabilities\FileAssociations" 'SassyPlayer.PluginPackage' '.sassyplugin'
    $protocol = "$key\Classes\sassyplayer"
    Assert-Registered "$protocol\shell\open\command" ('"{0}\sassy-player.exe" --market-url "%1"' -f $dir)
    Assert-Registered $protocol '' 'URL Protocol'
    Assert-Registered "$type\shell" 'open'
    $command = '"{0}\sassy-player.exe" "%1"' -f $dir
    Assert-Registered "$type\shell\open\command" $command
    Assert-Registered "$verb\command" $command
    Assert-Registered "$type\DefaultIcon" ('"{0}\shell\sassy-plugin.ico",0' -f $dir)
    if ((Get-FileHash "$dir\shell\sassy-plugin.ico").Hash -ne (Get-FileHash $icon).Hash) { throw 'Icon changed' }
    Assert-Registered "$type\ShellEx\{8895B1C6-B41F-4C1C-A562-0D564250836F}" $handler
    Assert-Registered "$key\PreviewHandlers" 'Sassy Player Plugin Preview' $handler
    Assert-Registered $clsid '{6D2B5079-2F0B-48DD-AB7F-97CEC514D30B}' 'AppID'
    Assert-Registered "$clsid\ProgID" 'SassyPlayer.PluginPackage'
    Assert-Registered "$clsid\VersionIndependentProgID" 'SassyPlayer.PluginPackage'
    Assert-Registered $server 'Apartment' 'ThreadingModel'
    $old = (Get-Item -LiteralPath $server).GetValue('')
    $lock = [IO.File]::OpenRead($old)
    try {
        Invoke-PluginFixture old
        Invoke-PluginFixture new
        $new = (Get-Item -LiteralPath $server).GetValue('')
        if ($old -eq $new -or (Get-FileHash $new).Hash -ne $hash) { throw 'Side-by-side upgrade failed' }
    } finally { $lock.Dispose() }
    Invoke-PluginFixture new
    Assert-Gone $old
    Invoke-PluginFixture remove "_?=$dir"
    foreach ($path in $verb, $type, $clsid, $extension, "$dir\shell") { Assert-Gone $path }
    Assert-Registered "$key\PreviewHandlers" $null $handler
    Assert-Registered "$key\Capabilities\FileAssociations" $null '.sassyplugin'
    Assert-Gone $protocol
    New-Item -Path $extension | Out-Null
    Set-Item -LiteralPath $extension -Value 'Example.Other'
    Invoke-PluginFixture new
    Assert-Registered $extension 'Example.Other'
    Assert-Registered "$verb\command" $command
    Set-Item -LiteralPath "$protocol\shell\open\command" -Value 'custom protocol'
    Set-Item -LiteralPath "$verb\command" -Value 'custom command'
    Invoke-PluginFixture remove "_?=$dir"
    Assert-Registered $extension 'Example.Other'
    Assert-Registered "$verb\command" 'custom command'
    Assert-Registered "$protocol\shell\open\command" 'custom protocol'
    Write-Output 'Plugin associations, preview registration, locked upgrades and cleanup passed.'
} finally {
    if ($name -match '^SassyPlayerPluginTest-[0-9a-f]{32}$') {
        if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
        if ((Test-Path -LiteralPath $dir) -and ((Resolve-Path -LiteralPath $dir).Path -eq [IO.Path]::GetFullPath($dir))) {
            Remove-Item -LiteralPath $dir -Recurse -Force
        }
    }
}

# The update key. Loaded by release.ps1.
#
# Every update is signed with a private key that stays on the developer's computer.
# The app has the matching public key and refuses anything else.
$keyFile = Join-Path $HOME 'Sassy Player Keys/update-key.txt'
$publicKeyFile = Join-Path $PSScriptRoot '../../crates/sassy-updater/src/update-key.pub'

function New-UpdateKey {
    if (Test-Path -LiteralPath $keyFile) { throw "You already have a key: $keyFile" }
    $settings = [Security.Cryptography.CngKeyCreationParameters]::new()
    $settings.ExportPolicy = 'AllowPlaintextExport'
    $key = [Security.Cryptography.CngKey]::Create(
        [Security.Cryptography.CngAlgorithm]::ECDsaP256, $null, $settings)
    try {
        $private = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
        $null = New-Item -ItemType Directory -Force -Path (Split-Path $keyFile)
        [IO.File]::WriteAllText($keyFile, [Convert]::ToBase64String($private))
        [IO.File]::WriteAllText($publicKeyFile, "$(Get-PublicKey $key)`n")
    } finally {
        $key.Dispose()
    }
}

function Open-UpdateKey {
    if (-not (Test-Path -LiteralPath $keyFile)) {
        throw "The update key is missing. Copy your backup to: $keyFile"
    }
    $private = [Convert]::FromBase64String([IO.File]::ReadAllText($keyFile).Trim())
    $key = [Security.Cryptography.CngKey]::Import(
        $private, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    if ((Get-PublicKey $key) -ne [IO.File]::ReadAllText($publicKeyFile).Trim()) {
        throw 'This update key does not match the app. People could not install the update.'
    }
    $key
}

# The app reads the key as 04, x, y in hex.
function Get-PublicKey($key) {
    $blob = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    '04' + -join ($blob[8..71] | ForEach-Object { $_.ToString('x2') })
}

# Writes <file>.sha256 and <file>.sha256.sig next to the file.
function Write-UpdateSignature($key, [string]$path) {
    $name = Split-Path $path -Leaf
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
    $text = [Text.Encoding]::ASCII.GetBytes("$hash  $name`n")
    $signer = [Security.Cryptography.ECDsaCng]::new($key)
    try {
        $signature = $signer.SignData($text, [Security.Cryptography.HashAlgorithmName]::SHA256)
    } finally {
        $signer.Dispose()
    }
    [IO.File]::WriteAllBytes("$path.sha256", $text)
    [IO.File]::WriteAllBytes("$path.sha256.sig", $signature)
    "$path.sha256", "$path.sha256.sig"
}

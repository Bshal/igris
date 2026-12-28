# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The maintainer's update key. Igris only installs updates signed with it. release.ps1 uses this; nobody else needs it.
#   .\sign.ps1 -New                make the key (once, ever)
#   .\sign.ps1 -Backup key.txt     save a copy protected by a password you choose
#   .\sign.ps1 -Restore key.txt    bring that copy back, for example on a new PC
#   .\sign.ps1 -Exe Igris.exe -Version 1.2.3     sign a release: adds a signed note to the end of the file
param([switch]$New, [string]$Backup, [string]$Restore, [string]$Exe, [string]$Version,
    [string]$Key = "$env:USERPROFILE\.igris\update.key", [string]$Pub = "$PSScriptRoot\res\update.pub")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security, System.Core
$note = [Text.Encoding]::ASCII.GetBytes('Igris update key')
function Get-Full([string]$p) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) }
function Get-Hex([byte[]]$b) { [BitConverter]::ToString($b).Replace('-', '').ToLower() }
function Save-Key([byte[]]$b) { # locked to this Windows account
    if (Test-Path $Key) { throw "there is already a key at $Key" }
    New-Item -ItemType Directory -Force (Split-Path $Key) | Out-Null
    [IO.File]::WriteAllBytes((Get-Full $Key), [Security.Cryptography.ProtectedData]::Protect($b, $note, 'CurrentUser'))
}
function Read-Key { , [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes((Get-Full $Key)), $note, 'CurrentUser') }
function Get-Public([byte[]]$b) { Get-Hex $b[8..71] } # the blob is: 8 bytes of header, X, Y, then the secret
function Get-Keys([byte[]]$salt, [string]$ask) { # password -> 32 bytes to encrypt with, 32 to detect changes
    $s = Read-Host $ask -AsSecureString
    $p = [Runtime.InteropServices.Marshal]::SecureStringToGlobalAllocUnicode($s)
    try { $t = [Runtime.InteropServices.Marshal]::PtrToStringUni($p) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeGlobalAllocUnicode($p) }
    if ($t.Length -lt 12) { throw 'use at least 12 characters' }
    , (New-Object Security.Cryptography.Rfc2898DeriveBytes($t, $salt, 600000, [Security.Cryptography.HashAlgorithmName]::SHA256)).GetBytes(64)
}
if ($New) {
    $p = New-Object Security.Cryptography.CngKeyCreationParameters
    $p.ExportPolicy = 'AllowPlaintextExport'
    $k = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $p) # no name: Windows keeps no copy
    $b = $k.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    Save-Key $b
    [IO.File]::WriteAllText((Get-Full $Pub), (Get-Public $b) + "`n")
    "key saved to $Key"
}
elseif ($Backup) {
    $b = Read-Key; $salt = New-Object byte[] 16; $iv = New-Object byte[] 16
    $r = [Security.Cryptography.RandomNumberGenerator]::Create(); $r.GetBytes($salt); $r.GetBytes($iv)
    $k = Get-Keys $salt 'Choose a password for the backup'
    $a = [Security.Cryptography.Aes]::Create(); $a.Key = $k[0..31]; $a.IV = $iv
    $c = $a.CreateEncryptor().TransformFinalBlock($b, 0, $b.Length)
    $d = [byte[]]($salt + $iv + $c)
    $m = (New-Object Security.Cryptography.HMACSHA256(, [byte[]]$k[32..63])).ComputeHash($d)
    [IO.File]::WriteAllText((Get-Full $Backup), [Convert]::ToBase64String([byte[]]($m + $d)))
    "backup saved to $Backup. Keep it somewhere other than this PC, and don't lose the password."
}
elseif ($Restore) {
    $x = [Convert]::FromBase64String([IO.File]::ReadAllText((Get-Full $Restore)))
    $d = [byte[]]$x[32..($x.Length - 1)]
    $k = Get-Keys ([byte[]]$d[0..15]) 'Password of the backup'
    if ((Get-Hex (New-Object Security.Cryptography.HMACSHA256(, [byte[]]$k[32..63])).ComputeHash($d)) -ne (Get-Hex $x[0..31])) { throw 'wrong password, or the backup is damaged' }
    $a = [Security.Cryptography.Aes]::Create(); $a.Key = $k[0..31]; $a.IV = [byte[]]$d[16..31]
    $c = [byte[]]$d[32..($d.Length - 1)]
    $b = $a.CreateDecryptor().TransformFinalBlock($c, 0, $c.Length)
    if ((Get-Public $b) -ne [IO.File]::ReadAllText((Get-Full $Pub)).Trim()) { throw 'this is not the key that Igris trusts' }
    Save-Key $b
    "key restored to $Key"
}
elseif ($Exe) {
    if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'the version must look like 1.2.3' }
    $b = Read-Key
    if ((Get-Public $b) -ne [IO.File]::ReadAllText((Get-Full $Pub)).Trim()) { throw 'this key is not the one Igris trusts (res\update.pub)' }
    $f = Get-Item $Exe
    $all = [IO.File]::ReadAllBytes($f.FullName)
    if ([Text.Encoding]::ASCII.GetString($all, [Math]::Max(0, $all.Length - 512), [Math]::Min(512, $all.Length)) -match 'igris-update 1') { throw 'this file is already signed' }
    $text = "igris-update 1`nversion $Version`nsha256 $((Get-FileHash $f -Algorithm SHA256).Hash.ToLower())`nsize $($f.Length)`n"
    $k = [Security.Cryptography.CngKey]::Import($b, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    $e = New-Object Security.Cryptography.ECDsaCng($k); $e.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
    $s = $e.SignData([Text.Encoding]::ASCII.GetBytes($text))
    [IO.File]::WriteAllBytes($f.FullName, [byte[]]($all + [Text.Encoding]::ASCII.GetBytes("${text}sig $(Get-Hex $s)`n")))
}
else { Get-Content $PSCommandPath -TotalCount 10 | Select-Object -Skip 4 }

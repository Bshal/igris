# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Builds the exe to publish: dist\Igris.exe and its SHA-256. Keeps this PC's user name and folders out of the file.
$ErrorActionPreference = 'Stop'
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$PSScriptRoot=igris", "--remap-path-prefix=$env:USERPROFILE=home") -join [char]0x1f
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
Push-Location $PSScriptRoot
try { cargo build --release --locked; if ($LASTEXITCODE) { throw 'build failed' } } finally { Pop-Location }
New-Item -ItemType Directory -Force "$PSScriptRoot\dist" | Out-Null
Copy-Item "$target\release\igris.exe" "$PSScriptRoot\dist\Igris.exe" -Force
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$PSScriptRoot\dist\Igris.exe"))
if ($text -match [regex]::Escape($env:USERNAME)) { throw 'the exe still contains your Windows user name' }
(Get-FileHash "$PSScriptRoot\dist\Igris.exe" -Algorithm SHA256).Hash.ToLower() + '  Igris.exe' | Set-Content "$PSScriptRoot\dist\Igris.exe.sha256" -Encoding ascii
Get-Item "$PSScriptRoot\dist\Igris.exe" | Select-Object Name, Length

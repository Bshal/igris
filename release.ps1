# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Builds and signs the exe to publish: dist\Igris.exe. It is the only file to upload. Keeps this PC's user name and folders out of it.
$ErrorActionPreference = 'Stop'
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @("-Ctarget-feature=+crt-static", "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$PSScriptRoot=igris", "--remap-path-prefix=$env:USERPROFILE=home") -join [char]0x1f
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
Push-Location $PSScriptRoot
try { cargo build --release --locked; if ($LASTEXITCODE) { throw 'build failed' } } finally { Pop-Location }
New-Item -ItemType Directory -Force "$PSScriptRoot\dist" | Out-Null
Copy-Item "$target\release\igris.exe" "$PSScriptRoot\dist\Igris.exe" -Force
# crt-static: a freshly installed Windows has no VCRUNTIME140.dll, and Igris would not open there.
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$PSScriptRoot\dist\Igris.exe"))
if ($text -match [regex]::Escape($env:USERNAME)) { throw 'the exe still contains your Windows user name' }
if ($text -match 'VCRUNTIME140') { throw 'the exe needs the Visual C++ runtime, which a fresh PC does not have' }
$version = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
& "$PSScriptRoot\sign.ps1" -Exe "$PSScriptRoot\dist\Igris.exe" -Version $version
Get-Item "$PSScriptRoot\dist\Igris.exe" | Select-Object Name, Length

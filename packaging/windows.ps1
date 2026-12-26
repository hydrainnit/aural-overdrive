# Builds dist\Aural Overdrive\Aural Overdrive.exe and a zip of it. Run on Windows, in PowerShell.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
# The C runtime goes inside the program, so nothing else has to be installed.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release -p ao-app --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$out = "dist\Aural Overdrive"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item "$target\x86_64-pc-windows-msvc\release\aural-overdrive.exe" "$out\Aural Overdrive.exe" -Force
Compress-Archive -Path "$out\*" -DestinationPath "dist\Aural-Overdrive-windows-x64.zip" -Force
Write-Output $out

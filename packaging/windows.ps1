# Builds the Windows installer and the portable zip into dist. Run on Windows, in PowerShell.
# Needs Rust and Inno Setup 6 (https://jrsoftware.org/isinfo.php).
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
# The C runtime goes inside the program, so nothing else has to be installed.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release -p ao-app --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$out = "dist\Aural Overdrive"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item "$target\x86_64-pc-windows-msvc\release\aural-overdrive.exe" "$out\Aural Overdrive.exe"
Copy-Item assets\Licences.html $out
Copy-Item LICENSE "$out\LICENSE.txt"

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 was not found" }
& $iscc /Qp "/DVersion=$version" packaging\windows.iss
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# The portable version is the same program with a note beside it: settings then stay in its own folder.
Set-Content "$out\portable.txt" "This file makes AO portable: it keeps its settings in the Data folder here. Delete it to use your Windows profile instead."
$zip = "dist\Aural-Overdrive-$version-windows-x64-portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path $out -DestinationPath $zip
Remove-Item "$out\portable.txt"
Get-ChildItem dist -File | Format-Table Name, Length

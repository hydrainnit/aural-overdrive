# Tries what packaging/windows.ps1 made, on a throwaway Windows computer such as a GitHub runner:
# install, start, update and uninstall, then the same for the portable version.
param([string]$Shots = "")
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
function Say($t) { Write-Output "== $t" }
function Need($ok, $t) { if (-not $ok) { throw "FAILED: $t" }; Write-Output "ok  $t" }
# The program has no console, so its words are read from a file.
function Ask($exe, $words) { $o = New-TemporaryFile; $e = New-TemporaryFile; $p = Start-Process $exe $words -Wait -PassThru -NoNewWindow -RedirectStandardOutput $o -RedirectStandardError $e; return @($p.ExitCode, ((Get-Content $o -Raw) + (Get-Content $e -Raw)).Trim()) }
function Shot($n) { if (-not $Shots) { return }; Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $m = New-Object System.Drawing.Bitmap $b.Width, $b.Height; [System.Drawing.Graphics]::FromImage($m).CopyFromScreen(0, 0, 0, 0, $m.Size); $m.Save("$Shots\$n.png") }
# Presses keys in whichever window is in front.
function Press($k) { Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait($k); Start-Sleep 2 }
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$setup = Get-Item "dist\*-setup.exe"; $zip = Get-Item "dist\*-portable.zip"
$app = "$env:LOCALAPPDATA\Programs\Aural Overdrive"; $exe = "$app\Aural Overdrive.exe"

# A stand-in for GitHub's list of releases, holding these very files as version 99.
$port = 45871
$list = @{ tag_name = "v99.0.0"; name = "Test"; body = ""; html_url = ""; published_at = "2026-01-01"; assets = @($setup, $zip | ForEach-Object { @{ name = $_.Name; size = $_.Length; digest = "sha256:" + (Get-FileHash $_).Hash.ToLower(); browser_download_url = "http://127.0.0.1:$port/" + $_.Name } }) }
$web = "$env:RUNNER_TEMP\web"; New-Item -ItemType Directory -Force "$web\repos\hydrainnit\aural-overdrive\releases" | Out-Null
$list | ConvertTo-Json -Depth 6 | Set-Content "$web\repos\hydrainnit\aural-overdrive\releases\latest"
Copy-Item $setup, $zip $web
$server = Start-Process python "-m http.server $port --bind 127.0.0.1 --directory `"$web`"" -PassThru -WindowStyle Hidden
Start-Sleep 2; $env:AO_UPDATES = "http://127.0.0.1:$port"
try {
    if ($Shots) {
        Say "Pictures of the installer"
        Start-Process $setup; Start-Sleep 6; Shot "setup-1"; Press "{ENTER}"; Shot "setup-2"; Press "{ENTER}"; Shot "setup-3"; Press "{ENTER}"; Start-Sleep 8; Shot "setup-4"
        Get-Process | Where-Object { $_.ProcessName -like "*-setup*" -or $_.Path -eq $exe } | Stop-Process -Force; Start-Sleep 2
    }
    Say "Installer"
    $p = Start-Process $setup "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" -Wait -PassThru
    Need ($p.ExitCode -eq 0) "installs"
    Need (Test-Path $exe) "puts the program in your own Programs folder"
    Need (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Aural Overdrive.lnk") "adds a Start menu entry"
    $key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C1E2B1D-5B0A-4B39-9C5F-2F0A7D1E9A44}_is1"
    Need ((Get-ItemProperty $key).DisplayVersion -eq $version) "is listed under installed apps"
    Need ((Get-Item $exe).VersionInfo.FileDescription -eq "Aural Overdrive") "carries its name and icon"
    $a = Ask $exe "--version"; Need ($a[1] -eq $version) "runs and says $version"

    Say "Window"
    $p = Start-Process $exe -PassThru; Start-Sleep 12; $p.Refresh()
    Write-Output "    running: $(-not $p.HasExited), window: '$($p.MainWindowTitle)', memory: $([int]($p.WorkingSet64 / 1MB)) MB"
    Need (-not $p.HasExited) "stays open"
    Need ($p.MainWindowTitle -eq "Aural Overdrive") "shows its window"
    Shot "window"
    $q = Start-Process $exe -PassThru; Start-Sleep 5; $q.Refresh(); Need $q.HasExited "a second start gives way to the first"
    $null = $p.CloseMainWindow(); if (-not $p.WaitForExit(10000)) { Stop-Process $p; Need $false "closes when asked" }; Need $true "closes when asked"

    $p = Start-Process $exe "--mini" -PassThru; Start-Sleep 8; Shot "mini"; $p.Refresh(); Write-Output "    small player: window '$($p.MainWindowTitle)'"; Stop-Process $p -Force; Start-Sleep 1

    Say "Update"
    Set-Content "$app\Licences.html" "old"
    $a = Ask $exe "--update"; Write-Output "    $($a[1])"; Need ($a[0] -eq 0) "downloads, checks and starts the installer"
    for ($i = 0; $i -lt 60 -and (Get-Content "$app\Licences.html" -TotalCount 1) -eq "old"; $i++) { Start-Sleep 1 }
    Need ((Get-Content "$app\Licences.html" -TotalCount 1) -ne "old") "puts the new version in place"
    while (Get-Process | Where-Object { $_.ProcessName -like "*-setup*" }) { Start-Sleep 1 }

    Say "Update while AO is open"
    $p = Start-Process $exe -PassThru; Start-Sleep 8
    $u = Start-Process $setup "/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /AOSTART=1" -PassThru; Start-Sleep 4
    $p.Refresh(); $null = $p.CloseMainWindow(); $null = $p.WaitForExit(10000)
    Need ($u.WaitForExit(90000)) "waits for AO to close, then finishes"
    Start-Sleep 6; $r = Get-Process | Where-Object { $_.Path -eq $exe }
    Need ($r.Count -eq 1 -or $r) "opens AO again"
    $r | ForEach-Object { $null = $_.CloseMainWindow(); $null = $_.WaitForExit(10000) }

    Say "Uninstaller"
    if ($Shots) { Start-Process "$app\unins000.exe"; Start-Sleep 5; Shot "uninstall"; Press "{ENTER}"; Write-Output "    left open: $((Get-Process | Where-Object { $_.ProcessName -like "_*" -or $_.ProcessName -like "unins*" -or $_.Path -eq $exe }).ProcessName)" }
    $p = Start-Process "$app\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$env:TEMP\unins.log`"" -Wait -PassThru; Start-Sleep 3
    if (Test-Path $exe) { Get-Content "$env:TEMP\unins.log" -Tail 25; Get-Process | Where-Object { $_.Path -like "$app*" } | Format-Table Id, Path }
    Need (-not (Test-Path $exe)) "removes the program"
    Need (-not (Test-Path $key)) "leaves the list of installed apps"
    Need (Test-Path "$env:APPDATA\Aural Overdrive Player") "keeps your settings unless you say otherwise"

    Say "Portable"
    $d = "$env:RUNNER_TEMP\portable"; Expand-Archive $zip $d; $pdir = "$d\Aural Overdrive"; $pexe = "$pdir\Aural Overdrive.exe"
    $p = Start-Process $pexe -PassThru; Start-Sleep 8; $p.Refresh(); Need (-not $p.HasExited) "opens without installing"
    $null = $p.CloseMainWindow(); $null = $p.WaitForExit(10000)
    Need (Test-Path "$pdir\Data\settings.json") "keeps its settings beside it"
    Set-Content "$pdir\Licences.html" "old"
    $a = Ask $pexe "--update"; Write-Output "    $($a[1])"; Need ($a[0] -eq 0) "updates itself"
    Need ((Get-Content "$pdir\Licences.html" -TotalCount 1) -ne "old") "has the new files"
    $a = Ask $pexe "--version"; Need ($a[1] -eq $version) "still runs"
    Need (Test-Path "$pdir\Data\settings.json") "kept its settings"
} finally { Stop-Process $server -ErrorAction SilentlyContinue }
Say "All good"

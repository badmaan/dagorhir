param([string]$Game, [string]$Runtime, [string]$Data = "$env:LOCALAPPDATA\larp\data")
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
function Pick($label, $name) {
    Add-Type -AssemblyName System.Windows.Forms
    $dialog = New-Object System.Windows.Forms.OpenFileDialog
    $dialog.Title = $label
    $dialog.Filter = "$name|$name"
    if ($dialog.ShowDialog() -ne 'OK') { throw 'No file selected.' }
    $dialog.FileName
}
function Check($file, $hash) {
    if ((Get-FileHash -LiteralPath $file).Hash -ne $hash) { throw "Wrong version of $file" }
}
$pm = "$PSScriptRoot\PresentMon-2.6.1-x64.exe"
$zip = "$PSScriptRoot\ViceHook-0.6.1-windows-x64.zip"
Check $pm 809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a
Check $zip cb56e6d23a53651a406c8c777b998da8b4ca7d3501dace068b5763c99a2cbc5c
if (!$Runtime) { $Runtime = Split-Path (Pick 'Select Dagorhir' 'larp.exe') }
if (!$Game) { $Game = Pick 'Select the game executable' 'game_scarlett_master.exe' }
if (Get-Process larp -ErrorAction SilentlyContinue) { throw 'Close Dagorhir first.' }
if (!(Test-Path -LiteralPath "$Data\7952987A\saves")) { throw 'A free-roam save is required.' }
if (Get-ChildItem "$env:LOCALAPPDATA\larp\mods\*" -Include *.asi,*.dll -ErrorAction SilentlyContinue) {
    throw 'A global mod would affect this run. Use a clean profile.'
}
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio C++ Build Tools with the Windows SDK.' }
$out = "$PSScriptRoot\runs\$(Get-Date -Format yyyyMMdd-HHmmss)"
if ($out.Length -gt 190 -or $out -match '[^ -~]') { throw 'Use a short ASCII folder path.' }
$bin = "$out\bin"
New-Item -Type Directory -Path "$bin\mods","$out\data" | Out-Null
Write-Host "Results in $out"
Copy-Item -LiteralPath "$Data\7952987A" "$out\data" -Recurse
foreach ($name in 'larp.exe','SDL3.dll','shader-replace') { Copy-Item -LiteralPath "$Runtime\$name" $bin -Recurse }
Expand-Archive -LiteralPath $zip -DestinationPath "$out\hook"
Copy-Item -LiteralPath "$out\hook\bin\ViceHook.dll" "$bin\mods"
Push-Location -LiteralPath $out
try {
    $env:VCVARS = "$vs\VC\Auxiliary\Build\vcvars64.bat"
    cmd.exe /d /c 'call "%VCVARS%" && cl /nologo /O2 /MT /EHsc /std:c++17 /fp:strict /DNOMINMAX /DWIN32_LEAN_AND_MEAN /D_CRT_SECURE_NO_WARNINGS /Ihook\SDK\inc /LD ..\..\Downtown.cpp hook\SDK\lib\ViceHook.lib /link /out:bin\mods\Downtown.asi'
    if ($LASTEXITCODE) { throw 'Building Downtown.asi failed.' }
} finally { Pop-Location }
Set-Content -LiteralPath "$out\idle.csv" -Value '0,0,0,0,0,0,0' -Encoding ASCII
$env:LARP_DATA_DIR = "$out\data"
$env:LARP_GAME_DIR = Split-Path $Game
if (Test-Path -LiteralPath "$Runtime\dlss") { $env:LARP_DLSS_PATH = "$Runtime\dlss" }
$env:LARP_RESOLUTION = '3840x2160'
$env:LARP_UPSCALER = 'dlss'
$env:LARP_UPSCALER_SCALE = '0.6667'
$env:LARP_DLSS_PRESET = 'K'
$env:LARP_FRAME_RATE = '60'
$env:LARP_DISPLAY_MODE = 'borderless'
$env:LARP_SKIP_INTRO = '1'
$env:LARP_MONKEY_SCRIPT = "$out\idle.csv"
$env:LARP_MONKEY_WARMUP_FRAMES = '1000000'
$env:LARP_INPUT_SCRIPT = "$PSScriptRoot\input.txt"
$env:LARP_DOWNTOWN_STRESS = $out
$env:RUST_LOG = 'info'
$log = "$out\larp.log"
$proc = Start-Process "$bin\larp.exe" -WorkingDirectory $Runtime -ArgumentList "run `"$Game`" --execute --console series-x" -RedirectStandardError $log -RedirectStandardOutput "$out\stdout.log" -PassThru
$setup = $false
try {
    Write-Host 'Loading and warming up. Leave the game focused.'
    do {
        Start-Sleep -Milliseconds 400
        if ($proc.HasExited) { throw 'Game exited before the test. Check larp.log.' }
        $events = Get-Content "$out\events.csv" -ErrorAction SilentlyContinue
        if ($events -match ',fail,') { throw ($events -match ',fail,') }
        if (!$setup) {
            $stable = $null
            $loaded = $false
            foreach ($line in (Select-String -LiteralPath $log -SimpleMatch 'draws/frame').Line) {
                $line = $line -replace '\x1b\[[0-9;]*m',''
                if ($line -notmatch '(\d+) draws/frame; dropped per frame: (\d+) without a host pipeline \((\d+) being made\), (\d+) indirect') { continue }
                $draws = [int]$Matches[1]
                if ($draws -ge 9000) { $loaded = $true }
                if (!$loaded -or $draws -lt 4500 -or $draws -gt 8500 -or ($Matches[2]+$Matches[3]+$Matches[4]) -ne '000') { $stable = $null; continue }
                $stamp = [datetime]::Parse($line.Split(' ')[0])
                if (!$stable) { $stable = $stamp }
                if (($stamp - $stable).TotalSeconds -ge 10) {
                    New-Item -ItemType File "$out\setup" | Out-Null
                    $setup = $true
                    break
                }
            }
        }
        if (((Get-Date) - $proc.StartTime).TotalSeconds -gt 264) { throw 'Missed the warm-up deadline. Check your save and logs, then retry with warm caches.' }
    } until ($events -match ',ready,')
    $monitor = Start-Process $pm -PassThru -ArgumentList "--process_id $($proc.Id) --session_name Downtown$($proc.Id) --no_track_display --no_track_gpu --output_file `"$out\pm.csv`" --timed 45 --terminate_after_timed --no_console_stats --qpc_time"
    Start-Sleep -Seconds 2
    if ($monitor.HasExited) { throw 'PresentMon failed to start. Check capture permissions.' }
    New-Item -ItemType File "$out\go" | Out-Null
    if (!$monitor.WaitForExit(55000) -or $monitor.ExitCode) { throw 'PresentMon capture failed.' }
    & "$PSScriptRoot\Score.ps1" $out | Tee-Object -Variable score | Format-List
    $score | Export-Csv "$out\score.csv" -NoTypeInformation
} finally {
    if (!$proc.HasExited) { [void]$proc.CloseMainWindow() }
}

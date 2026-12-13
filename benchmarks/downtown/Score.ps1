param([Parameter(Mandatory=$true)][string]$Folder)
$ErrorActionPreference = 'Stop'
$events = Import-Csv -LiteralPath "$Folder\events.csv"
function Events($name) { $events | Where-Object event -eq $name }
foreach ($name in 'boot','sync','start','end') {
    if (@(Events $name).Count -ne 1) { throw "Missing or duplicate $name event" }
}
if ((Events 'fail') -or (Events 'boot').detail -notmatch '^hz=(\d+) build=1794606036 hook=1537$') {
    throw 'The scene failed or used an unsupported build.'
}
$hz = [long]$Matches[1]
$start = [long](Events 'start').qpc
$end = [long](Events 'end').qpc
$duration = ($end - $start) / $hz
$action = $events | Where-Object { [long]$_.qpc -ge $start -and [long]$_.qpc -le $end }
$drops = @($action | Where-Object event -eq 'drop')
$planes = @($drops | Where-Object detail -match '^\d+ (duster|mammatus|dodo) ')
$shots = @($action | Where-Object event -eq 'shot')
if ($duration -lt 36 -or $duration -gt 36.2 -or @(Events 'spawn').Count -ne 32 -or
    $drops.Count -ne 32 -or $planes.Count -ne 8 -or @(Events 'explosion').Count -ne 32 -or
    !$shots.Count -or @(Events 'camera').Count -lt 30) { throw 'Incomplete action. Check events.csv.' }

$frames = Import-Csv -LiteralPath "$Folder\pm.csv"
if (!$frames -or @($frames | Group-Object Application,ProcessID,SwapChainAddress).Count -ne 1 -or
    $frames[0].Application -notin 'larp.exe','vodka.exe' -or !$frames[0].SwapChainAddress) {
    throw 'Expected frames from one game process and one swap chain.'
}
$first = $null
$ms = @(foreach ($row in $frames) {
    if ($row.MsBetweenPresents -eq 'NA') { continue }
    $d = [double]$row.MsBetweenPresents
    $q = [long]$row.TimeInQPC
    if ($d -le 0 -or $q -le 0) { throw 'Invalid PresentMon data. Use QPC timestamps.' }
    $prev = $q - $d * $hz / 1000
    if ($null -eq $first) { $first = $prev }
    if ($prev -ge $start -and $q -le $end) { $d }
})
if (!$ms.Count -or $first -gt $start -or $q -lt $end -or
    [math]::Abs(($ms | Measure-Object -Sum).Sum / 1000 - $duration) -ge 0.15) {
    throw 'PresentMon did not cover the full action. No score.'
}
$ms = $ms | Sort-Object -Descending
function Rate($fraction) {
    $n = [math]::Ceiling($ms.Count * $fraction)
    [math]::Round(1000 * $n / ($ms | Select-Object -First $n | Measure-Object -Sum).Sum, 2)
}
[pscustomobject]@{
    Frames = $ms.Count
    AverageFPS = Rate 1
    Low1 = Rate 0.01
    Low01 = Rate 0.001
    Shots = $shots.Count
    Impacts = @(Events 'collision').Count
}

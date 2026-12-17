#Requires -Version 7.0
param(
    [Parameter(Mandatory=$true)][string]$Game,
    [Parameter(Mandatory=$true)][string]$Cycle,
    [ValidateSet('baseline','portal','hom','impostor','archive','ramstream','no-lod','no-spatial','fast')][string]$Mode = 'baseline',
    [ValidateSet('low','medium','high')][string]$Quality = 'low',
    [string]$Executable = (Join-Path $PSScriptRoot '..\xray-rust.exe'),
    [string]$Output = (Join-Path (Get-Location) 'retail-performance'),
    [ValidateRange(0,20)][int]$SkipWindows = 2,
    [switch]$NoGpuTiming
)
$ErrorActionPreference = 'Stop'
$Game = (Resolve-Path -LiteralPath $Game).Path
$Executable = (Resolve-Path -LiteralPath $Executable).Path
if (!(Test-Path -LiteralPath (Join-Path $Game 'fsgame.ltx') -PathType Leaf)) { throw 'Expected an installed CoP 1.6.02 directory with fsgame.ltx.' }
$version = (& $Executable --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Could not query engine version.' }
$dir = Join-Path $Output ("{0}-{1}-{2}" -f (Get-Date -Format 'yyyyMMdd-HHmmssfff'),$Mode,$Quality)
New-Item -ItemType Directory -Force $dir | Out-Null
$dir = (Resolve-Path -LiteralPath $dir).Path
$stdout = Join-Path $dir 'stdout.log'
$stderr = Join-Path $dir 'stderr.log'
$save = Join-Path $dir 'benchmark.xrsave'
$flags = @{
    XRAY_FAST_RENDER='0'; XRAY_MT_LOD='0'; XRAY_HOM_CULL='0'; XRAY_PORTAL_CULL='0'
    XRAY_ARCHIVE_STREAM='0'; XRAY_TEXTURE_STREAM='0'
    XRAY_AUTHORED_LOD='1'; XRAY_SPATIAL_CULL='1'
    XRAY_GPU_TIMING=$(if ($NoGpuTiming) {'0'} else {'1'})
}
switch ($Mode) {
    fast {$flags.XRAY_FAST_RENDER='1';$flags.XRAY_PORTAL_CULL='1';$flags.XRAY_HOM_CULL='1'}
    portal {$flags.XRAY_PORTAL_CULL='1'}
    hom {$flags.XRAY_HOM_CULL='1'}
    impostor {$flags.XRAY_MT_LOD='1'}
    archive {$flags.XRAY_ARCHIVE_STREAM='1'}
    ramstream {$flags.XRAY_TEXTURE_STREAM='1'}
    'no-lod' {$flags.XRAY_AUTHORED_LOD='0'}
    'no-spatial' {$flags.XRAY_SPATIAL_CULL='0'}
}
$previous = @{}
foreach ($key in $flags.Keys) {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key,'Process')
    [Environment]::SetEnvironmentVariable($key,$flags[$key],'Process')
}
$ram = [System.Collections.Generic.List[object]]::new()
$process = $null
try {
    # Start-Process joins arguments; quote each path/value, rejecting embedded quotes.
    $arguments = @('play-session',$Game,'zaton',$Quality,$Cycle,'18',$save)
    if ($arguments | Where-Object { $_ -match '"' }) { throw 'Double quotes are not supported in benchmark arguments.' }
    $quoted = ($arguments | ForEach-Object { '"' + ($_ -replace '(\\+)$','$1$1') + '"' }) -join ' '
    Write-Host "Mode: $Mode. Enter the game, use Forward renderer and the same resolution/route for each run. Play at least 60 seconds after loading; exit normally when done."
    Write-Host "Logs: $dir"
    $process = Start-Process -FilePath $Executable -ArgumentList $quoted -WorkingDirectory (Split-Path -Parent $Executable) -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!$process.HasExited) {
        try {
            $process.Refresh()
            $ram.Add([pscustomobject]@{
                elapsed_s=[math]::Round($clock.Elapsed.TotalSeconds,2)
                working_set_mib=[math]::Round($process.WorkingSet64 / 1MB,2)
                private_mib=[math]::Round($process.PrivateMemorySize64 / 1MB,2)
            })
        } catch { if (!$process.HasExited) { Write-Warning $_ } }
        Start-Sleep -Seconds 1
    }
    $process.WaitForExit()
} finally {
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key],'Process') }
}
$ram | Export-Csv -NoTypeInformation -Path (Join-Path $dir 'ram.csv')
$rows = @(
    Get-Content -LiteralPath $stdout | ForEach-Object {
        if ($_ -match 'XRAY_PERF: frames=(\d+); fps=([\d.]+); average_ms=([\d.]+); max_ms=([\d.]+);.*resolution=(\d+)x(\d+)') {
            [pscustomobject]@{frames=[int]$Matches[1];fps=[double]$Matches[2];average_ms=[double]$Matches[3];max_ms=[double]$Matches[4];resolution="$($Matches[5])x$($Matches[6])"}
        }
    }
)
$rows | Export-Csv -NoTypeInformation -Path (Join-Path $dir 'fps-windows.csv')
$measured = @($rows | Select-Object -Skip $SkipWindows)
$frames = ($measured | Measure-Object -Property frames -Sum).Sum
$totalMs = ($measured | ForEach-Object { $_.frames * $_.average_ms } | Measure-Object -Sum).Sum
$gpu = @(Get-Content -LiteralPath $stdout | ForEach-Object {
    if ($_ -match 'XRAY_GPU_TIME: samples=(\d+); last_scene_ms=Some\(([\d.eE+-]+)\); mean_scene_ms=Some\(([\d.eE+-]+)\)') {
        [pscustomobject]@{samples=[long]$Matches[1];last_scene_ms=[double]$Matches[2];cumulative_mean_scene_ms=[double]$Matches[3]}
    }
})
$gpu | Export-Csv -NoTypeInformation -Path (Join-Path $dir 'gpu.csv')
$summary = [ordered]@{
    version=$version;mode=$Mode;quality=$Quality;level='zaton';weather=$Cycle;hour=18
    flags=$flags;exit_code=$process.ExitCode;skipped_windows=$SkipWindows
    measured_windows=$measured.Count;frames=$frames
    resolution_values=@($measured | Select-Object -ExpandProperty resolution -Unique)
    weighted_fps=$(if ($frames -gt 0 -and $totalMs -gt 0) {[math]::Round(1000*$frames/$totalMs,2)} else {$null})
    min_window_fps=$(if ($measured.Count) {($measured | Measure-Object fps -Minimum).Minimum} else {$null})
    max_window_fps=$(if ($measured.Count) {($measured | Measure-Object fps -Maximum).Maximum} else {$null})
    max_frame_ms=$(if ($measured.Count) {($measured | Measure-Object max_ms -Maximum).Maximum} else {$null})
    peak_sampled_working_set_mib=($ram | Measure-Object working_set_mib -Maximum).Maximum
    peak_sampled_private_mib=($ram | Measure-Object private_mib -Maximum).Maximum
    last_gpu_report=$(if ($gpu.Count) {$gpu[-1]} else {$null})
    note='RAM covers the whole process including loading; GPU mean is cumulative scene-command timing, not full-frame time. FPS windows are rounded engine reports, not a 1% low measurement.'
}
$summary | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $dir 'summary.json')
$summary | ConvertTo-Json -Depth 6
if ($process.ExitCode -ne 0) { Write-Warning "Engine exited with $($process.ExitCode); keep logs." }
if ($measured.Count -lt 6) { Write-Warning 'Fewer than six measured FPS windows: repeat with a longer active session.' }
if ($summary.resolution_values.Count -gt 1) { Write-Warning 'Resolution changed; do not compare this run as a fixed-resolution benchmark.' }
Write-Host "Results: $dir"

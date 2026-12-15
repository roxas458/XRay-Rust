param(
    [Parameter(Mandatory=$true)][string]$Game,
    [string]$Model,
    [string]$Executable = (Join-Path $PSScriptRoot '..\xray-rust.exe')
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $Executable -PathType Leaf)) { throw "Executable not found: $Executable" }
if (-not (Test-Path -LiteralPath (Join-Path $Game 'fsgame.ltx') -PathType Leaf)) { throw 'Expected an installed Call of Pripyat game directory with fsgame.ltx.' }
$log = Join-Path (Get-Location) ('xray-validation-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.log')
function Invoke-Engine {
    param([string[]]$EngineArgs)
    & $Executable @EngineArgs 2>&1 | Tee-Object -FilePath $log -Append
    if ($LASTEXITCODE -ne 0) { throw "Engine failed ($LASTEXITCODE). See $log" }
}
Invoke-Engine -EngineArgs @('--version')
Invoke-Engine -EngineArgs @('check-demo')
if (-not $Model) {
    Invoke-Engine -EngineArgs @('list-models', $Game)
    Write-Host "Choose a listed model and run again with -Model. Log: $log"
    return
}
Invoke-Engine -EngineArgs @('check-model', $Game, $Model)
Invoke-Engine -EngineArgs @('view-model', $Game, $Model)
Write-Host "Log: $log. Inspect first-frame marker, textures and camera manually."

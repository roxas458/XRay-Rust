# 0.56.0 — Full Retail Validation & Performance Stabilization

Validation candidate, not a validated release. No new major renderer subsystem. The last confirmed GitHub build was 0.55.0 (run 49983715248); its results do not validate 0.55.1–0.56.0. No new compile/test or GeForce 920MX run has been performed. See [0.55.9 implementation notes](render-0559.md).

## Manual build gate
Open the Windows x64 validation workflow, select main, Run workflow. The manual-only workflow generates Cargo.lock if missing, checks all targets/features, tests base and native workspace, builds release and runs CLI smoke checks. Keep the validation artifact and resolved lockfile. A successful current-version artifact is named XRay-Rust-0.56.0-Windows-x64-experimental. A failure is not a retail validation result.

## Retail performance collection
Extract the build to a writable directory. Use PowerShell 7, a legally installed retail CoP 1.6.02, and a weather cycle shown by list-weather. Run from the extracted package:

```powershell
$Game = 'C:\Games\STALKER Call of Pripyat'
.\xray-rust.exe --version
.\xray-rust.exe list-weather $Game
$Cycle = '<listed-cycle>'
pwsh -File .\scripts\Test-RetailPerformance.ps1 -Game $Game -Cycle $Cycle -Mode baseline
```

The example game path and cycle are placeholders. Enter Zaton, use low quality and Forward renderer, keep resolution/weather fixed and repeat the same route at least twice. Play at least 60 seconds after loading and close normally. The script creates an isolated save path for each run, sets explicit experiment flags for the launched process and restores the shell environment. It records stdout/stderr separately, five-second FPS windows, sampled working-set/private RAM and reported GPU scene time (where supported). It skips two initial FPS reports by default. It does not automate movement, guarantee consistent settings, or measure actual VRAM or 1% lows. Peak RAM includes loading. GPU mean is cumulative and excludes UI/presentation; compare only like-for-like runs. The script has not been executed in PowerShell here.

Repeat individually with -Mode portal, hom, impostor, archive, ramstream, no-lod or no-spatial. The baseline uses existing default authored LOD and spatial culling, with optional experimental modes off. Inspect missing geometry near portals, tree switching, lighting and texture promotion. Keep the baseline if a mode regresses.

The previous reported 14–27 FPS is a historical range, not a measured average or controlled baseline. Do not claim a percentage improvement without comparable measurements. Collect summary.json, fps-windows.csv, ram.csv, gpu.csv and both logs. Record actual GPU/driver/resolution and screenshots if visible defects arise.

## Source changes
- Reserve checked world batch vertex/index capacities once instead of repeatedly growing vectors; retain existing per-mesh limits and return allocation failures.
- Validate a texture before streaming stage eligibility.
- Version and manual artifact name bumped, benchmark collection script added. No automatic workflow dispatch.

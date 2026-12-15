# 0.15.5 validation

CI validates Cargo dependencies, checks all targets, runs workspace tests and CLI smoke tests, builds the Windows executable and packages it only on success. No original game resources or GPU are available in CI.

For local validation extract the artifact to a separate directory and run:
    
    $game = 'C:\Games\STALKER'
    .\xray-rust.exe --version
    .\xray-rust.exe check-runtime
    .\xray-rust.exe check-details $game zaton
    .\xray-rust.exe check-alife $game zaton
    .\xray-rust.exe play-session $game zaton low default_clear 18 session-0155.xrsave 2>&1 | Tee-Object session-0155.log

Use a fresh save slot because NPC/door rosters may differ. Test the menu, walk, inspect foliage, NPC models/movement and interiors, then save/load. XRAY_DETAILS and XRAY_ALIFE_RENDER report imported/allocated models; they do not prove successful visual rendering. XRAY_GPU_PAYLOAD reports known resource payload (not measured VRAM). XRAY_PERF reports presented-frame cadence and submitted geometry in active gameplay, not hardware GPU time. Compare only the same settings and location. Inspect original assets locally; no retail resources included.

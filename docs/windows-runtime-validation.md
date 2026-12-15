# Windows runtime validation (0.15.1)

CI gates: dependency resolution and duplicate tree, all-target/all-feature check, base and full-feature workspace tests, release build, check-demo, check-runtime, package hash. Diagnostics include the resolved lockfile and individual command logs. The synthetic runtime smoke test does not load retail data, open a window or initialize an audio device.

## Local original-game validation

1. Extract the successful Windows x64 experimental artifact outside the original game directory.
2. Run the following in PowerShell, replacing the example path with the installed game directory:

       $game = 'C:\Games\STALKER'
       .\xray-rust.exe --version
       .\xray-rust.exe check-runtime
       .\xray-rust.exe list-weather $game

3. Choose a cycle actually printed by list-weather. Run:

       $cycle = Read-Host 'Weather cycle'
       .\xray-rust.exe play-session $game zaton low $cycle 18 session.xrsave 2>&1 | Tee-Object -FilePath session.log

4. Check the first rendered frame, start session, test WASD and right mouse look, shift/control/space, E door, F item pickup, I inventory, G drop, Esc pause, save/load, bilingual UI, weather and ambient sounds. Record failures and whether NPCs appear and move. The preview does not implement full original campaign, combat, or exact retail UI. Do not select a retail save file.

CI cannot confirm interactive rendering, original gameplay, audio output, or the user's local game installation. Record these separately. No retail resources are packaged.

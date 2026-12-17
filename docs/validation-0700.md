# 0.70.0 — Stabilization gate

Base: b32e4ffed44061cb2d21360aed674d8ce65a4394 (0.69.0).
This is a source stabilization candidate, not a confirmed playable release.

## Static fixes
- HUD fallback ignores invisible XML widgets and invalid accumulated geometry; the generic anchor table is retained for legacy template consumers.
- Explicit zero-count supplies no longer produce an item; existing supply keys can be merged when the distinct-key budget is full.
- Native task plans without usable initialization markers or metadata are excluded at installation instead of pausing the entire task manager.
- Four targeted regression tests added. None executed at commit time.

## Windows gate (manual)
Run the existing Windows x64 validation workflow from main. It resolves dependencies, checks all targets/features, tests base and full-feature workspace, builds an experimental release and runs check-demo/check-runtime. Capture the exact commit, run URL, logs, test results and artifact SHA256. A previous successful build does not validate this commit.

## Retail gate (CoP 1.6.02, local installation)
Use a fresh writable output directory, never overwrite original game saves. Follow the README and windows-runtime-validation.md. Record the version, log and separate pass/fail/not tested results for:
- Startup, original XML and texture coverage, menu, difficulty, settings, new game and deferred world loading.
- HUD/minimap/font alignment at 4:3, 16:10 and 16:9.
- NPC identity, online/offline transitions, dialogues, inventory pickup/drop, trade, native task transitions and rewards.
- Save and reload a new .xrsave; check NPC state, inventory, money and task state, and reward non-duplication.
- Record identical resolution, graphics settings, route and duration for original engine and Rust engine. Use scripts/Test-RetailPerformance.ps1 for the Rust run. No FPS parity claim without measurements.

Known limits: original campaign, level transitions, complete Lua API and exact UI remain partial. Synthetic tests and compilation do not establish retail playability. No proprietary assets are bundled.

## 0.70.1 follow-up
Windows run [50071590286](https://github.com/roxas458/XRay-Rust/actions/runs/50071590286) resolved dependencies but failed the all-feature check with two E0308 errors at native/inventory.rs:112. The trader maps inferred borrowed `&str` keys rather than owned `String`. The hotfix converts the keys and explicitly declares the map type. Remaining build and test stages were skipped in that run; a new manual run on the updated main is required.

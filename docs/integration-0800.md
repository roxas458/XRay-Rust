# 0.80.0 — Full Engine Integration, Stability & Native Build Validation

Candidate only. The last confirmed Windows run is 50072387327 (0.70.1, bc1527e0ec21d2626972d8ec3c2bfbc73a2ce0ae). The 0.71–0.79.1 comparison listed 62 changed files. Static review examined the integration boundaries and key changed modules, not a compiler-proven audit of every line.

## Corrections
- Lua integration tests now have their own Program fixture helper instead of calling a private sibling test function.
- Native task plans retain numbered condition-list boundaries: the first matched alternative in each list wins, and nil in one list does not suppress later lists. This is the supported native subset, not a claim of retail task_manager parity. Stage initialization only as needed rather than cloning the full Story for every already-initialized active task. Terminal/unavailable behavior and transaction boundary retained.
- Reconcile binder state even when the final desired binder is removed. Validate player item ownership against the authored actor when present; synthetic no-actor catalogs retain prior behavior.
- Reject ambiguous inventory grids instead of choosing the first XML control.
- Preserve third-party attribution for xrf-gamemtl.

## Build gates (manual workflow_dispatch)
Explicitly use Rust 1.100.1 for dependency resolution, metadata, check, tests and build. Verify checkout SHA and binary version; keep smoke logs and revision in the package. Existing all-target check, base and full-feature workspace tests, release build and SHA256 gate remain. check-runtime now also exercises canonical actor identity, generated supplies, Lua namespaces, info exclusions, task callback, once-only reward and snapshot restore. The same synthetic integration check is a workspace test. No test result is asserted until it actually executes.

## Retail validation after successful build
Use a new save base, not an original game save. Extract outside the game directory. Run check-runtime, probe, list-weather, then play-session on a fresh save. Inspect XRAY_CHARACTER_CATALOG and XML recovery, XRAY_INVENTORY_ACTOR/SUPPLIES, XRAY_ACTOR_CONDITION, XRAY_NPC_NAMED_RENDER, XRAY_ALIFE_SWITCH/SMART_HOME, XRAY_INFO_DEFINITIONS, XRAY_NATIVE_TASK_PLANS, XRAY_GAME_MATERIALS, XRAY_SURFACE_STEPS, XRAY_AMBIENT_CHANNELS, XRAY_MENU_MEDIA, XRAY_PERF. Check menu, character models, inventory, conversations, actual quest progress, save/load, footsteps, music, HUD, collisions and FPS. Test opt-in rendering options separately after default baseline. Original campaign bootstrap, exact retail UI, NPC/physics and renderer parity remain incomplete. No measured memory/FPS improvement claimed.

## Status
No local Rust toolchain or retail installation in the editing environment; fresh Actions dispatch is not exposed by the connected GitHub tools. The manual workflow has not been started by this change. Windows compilation, test counts, artifact and interactive retail results remain pending. Do not rerun an old commit. No original engine DLLs or retail assets added.

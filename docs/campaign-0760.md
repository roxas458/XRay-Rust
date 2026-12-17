# 0.76.0 — Original Quest & Campaign Runtime

Reference architecture: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d, src/xrGame/GametaskManager.cpp, GameTask.cpp and InfoPortion.cpp. Independent Rust adaptation; no original C++ or game scripts copied.

## Implemented
- Read authored info-portion disable lists from the existing mounted gameplay XML scan. Reject conflicting, invalid or unresolved lists. Store configuration separately from saved state. Granting a new portion removes declared active exclusions and emits events atomically; restoring flags does not replay effects. No flags granted just because they are declared. Configured file ordering, XML include support for these definitions, dialog/article/script payloads and full original transfer semantics remain pending.
- Task plans can use a qualified status_functor as the sole status authority, with supported native init/complete/fail actions and money reward. Explicit nil condlist alternative stays pending. Unknown rewards, timers, reversed tasks and mixed authorities are still rejected.
- Selected Lua callback adapter takes a task ID and returns nil/pending/active/complete/completed/fail/failed. It sees current story, A-Life and inventory snapshots. This is an explicit adapter contract, not verified compatibility with retail task_manager.script. Unselected or failing callbacks do not commit initialization or rewards. A failed VM is disabled; native plans continue. No automatic arbitrary script execution.
- Native task manager stages changes and money together; terminal tasks are not polled again. Existing save format retained; loaded story retains mounted info rules without replay. Conflicting task definitions no longer leave executable status metadata.
- Five added regression fixtures: exclusion restore and atomic event budget, selected status functor with once-only reward, nil status, read-only Lua bridge.

## Remaining
Original campaign bootstrap, complete CGameTask objectives and UI, original status functor calling convention, timers, item rewards, scripts xr_conditions/xr_effects, info callbacks/dialog association, full actor state machines and comparison with original CoP. No full campaign or original task manager parity claim.

## Validation
Manual Windows workflow, workspace tests and fresh retail session. Check XRAY_INFO_DEFINITIONS, XRAY_NATIVE_TASK_PLANS, XRAY_TASK_FUNCTOR_STOP and XRAY_TASK_TRANSITIONS. Verify task init, quest states, balances and save/reload; explicitly select trusted Lua modules for callback tests. No automatic build. Last verified CI 0.70.1; 0.71–0.76 unverified.

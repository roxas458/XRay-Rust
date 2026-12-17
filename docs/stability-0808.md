# 0.80.8 — Advanced Lua, Quest & Dialogue Stability

Source-only stabilization. No build, test execution or retail game run.

- Reconcile changed online NPC factory paths and clear stale declined bindings when their configured path changes. Remove binder registry keys even if destruction callback fails. Run actor binder reconciliation without an A-Life simulation.
- Share source bytes during nested module loads, release duplicate VM-side source buffers after successful initialization, and reject a second program installation. The original Program remains available for a new session.
- Add actor negative info aliases and prevent Lua writes to reserved xrr.* engine markers in both execution paths. Native save and campaign logic retains marker access.
- Reject duplicate dialogue choice references and excessive link totals. Route dialogue task grants through authored task metadata and idempotent native grant logic. A missing speaker no longer disables the whole VM before a callback runs.
- Release obsolete campaign timers; skip empty trigger batches.

Seven new regression fixtures cover internal markers, legacy script transactions, persistent aliases, module source release, changed binder factories, duplicate choices and terminal timers.

## Pending validation
Run the consolidated manual Windows validation in 0.81.0, including LuaJIT memory tests, retail script compatibility, dialogue transitions, task reward consistency and binder lifecycle. The selected-module adapter is not the full original luabind API; native story transactions do not roll back Lua-local mutations. Full campaign progression and memory leak elimination are not established.

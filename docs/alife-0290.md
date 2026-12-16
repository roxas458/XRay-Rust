# 0.29.0 — Native Object Registry & Advanced NPC Scheme Integration

- IX-Ray xr_logic.script, xr_remark.script and xr_animpoint.script reviewed as references for signal handling and smart cover semantics. No upstream code or assets copied.
- Lua context indexes NPCs by stable session-local ID, with separate story record namespace. alife():object(id) returns a handle for known offline or online NPCs. registered()/online() reflect the latest callback snapshot; removed NPC IDs do not resolve. This is not a full engine-wide object registry, native spawn/despawn or generation-safe recycled ID manager.
- Numbered on_signal LTX rules support exact signal name, optional simple +/- info conditions, exact target state. A trusted selected Lua callback can enqueue xray.npc_signal(id,name), with native story transaction rollback. Deliver on the next active frame to current-state rules only; retain until transition, clear when state changes, job is reassigned or save is restored. No synthetic animation completion/waypoint signals. Pending transient commands are not serialized.
- No changes to original animation controller, smart cover/animpoint behavior, original binder or full dynamic job reassignment. Existing active scheme and age save remains. Three added source tests, not executed.
- Windows workflow manual only. No compilation or original game validation.

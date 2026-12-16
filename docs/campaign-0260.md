# 0.26.0 — Original Script Compatibility & Native Game Object Runtime

- Session Lua userdata for actor, online NPCs and local story records reads current callback context. db.actor information/position methods, xray.game_object(id) and alife():story_object(id) are partial compatibility bindings; not complete game-object identity or lifecycle. Missing native IDs and story record positions fail explicitly.
- Literal require dependencies resolved from mounted scripts in dependency order with cycle, count and byte limits. Dynamic require and implicit globals not inferred. Discovery stops at long-bracket syntax. No host module loader.
- Optional XRAY_CAMPAIGN_UPDATE=module.function runs at approximately 4 Hz with simulated seconds. Only with explicitly configured program; errors roll back native story writes and disable the VM.
- xray.set_task_state enforces authored task membership and existing transitions. Arbitrary Lua locals remain session-only.
- Four new source tests: literal dependencies, object methods/update, rollback, selected dependency. None executed.
- Retail startup entry, dialogue callbacks, Smart Terrain jobs, complete Task Manager, Lua save persistence and cross-level transfer remain pending. Manual Windows workflow only.

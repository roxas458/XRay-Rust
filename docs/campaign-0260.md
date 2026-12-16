# 0.26.0 — Original Script Compatibility & Native Game Object Runtime

- Session Lua userdata for actor, online NPCs and local story records reads current callback context. db.actor information/position methods, xray.game_object(id) and alife():story_object(id) are partial compatibility bindings; not complete game-object identity or lifecycle. Missing native IDs and story record positions fail explicitly.
- Literal require dependencies resolved from mounted scripts in dependency order with cycle, count and byte limits. Dynamic require and implicit globals not inferred. Discovery stops at long-bracket syntax. No host module loader.
- Optional XRAY_CAMPAIGN_UPDATE=module.function runs at approximately 4 Hz with simulated seconds. Only with explicitly configured program; errors roll back native story writes and disable the VM.
- xray.set_task_state enforces authored task membership and existing transitions. Arbitrary Lua locals remain session-only.
- Known XML precondition/action callbacks can run on dialogue selection with actor and speaker userdata. Candidate visibility checks info and function availability only; the actual boolean predicate is evaluated on selection. Unknown callbacks, script_text, init_func and unverified retail calling conventions remain unsupported. Native story updates commit together; Lua locals cannot roll back.
- Six new source tests: literal dependencies, object methods/update, rollback, selected dependency, dialogue callback and gate validation. None executed.
- Retail startup entry, full dialogue callback compatibility, Smart Terrain jobs, complete Task Manager, Lua save persistence and cross-level transfer remain pending. Manual Windows workflow only.

# 0.25.0 — Persistent Lua Runtime & Full Campaign Initialization

This is an experimental foundation, not a fully initialized retail campaign.

- The game session can own one persistent LuaJIT VM. Modules have separate namespace environments; dependencies must be explicitly listed in load order. Lua globals and local module state survive calls until the session is reloaded or destroyed.
- Opt in using XRAY_CAMPAIGN_MODULES (comma-separated exact script stems in dependency order) and XRAY_CAMPAIGN_ENTRY (module.function). The bridge reads only exact mounted scripts/<stem>.script files, up to 32 modules and 8 MiB total. It does not choose an unverified vanilla initializer automatically. These are configuration variables, not an assertion that any particular retail script is supported.
- The first active campaign tick loads modules and runs the selected zero-argument initializer. Loading is read-only for native story state. A successful initializer writes an internal once marker to the story save; restoring a save recreates the VM and loads modules, but skips a previously recorded initializer. Arbitrary Lua globals are not serialized.
- Context bindings include info portions, validated task grants and task status, sampled zones, local numeric story-object records, NPC snapshots and actor position. These are snapshots and not full native game-object userdata.
- Callbacks have instruction and memory bounds. Failure discards native story changes and disables the VM; Lua-local changes cannot roll back. Trusted local sources only, not a security sandbox.
- A zero-argument boolean predicate API is available for future integration; original XML dialogue callback dispatch is still unsupported and remains fail-closed. No periodic Lua update callback is enabled yet.
- Five added source tests: persistent local state/once marker, rollback, read-only phases, ordered modules/story lookup/task grant, invalid configuration. Not compiled or executed.
- Original startup module and cutscene, full original Lua API, NPC dialogue callbacks, Smart Terrain jobs, squad lifecycle and cross-level transfer remain pending. Windows workflow_dispatch only.

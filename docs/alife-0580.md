# 0.58.0 — Original NPC Spawn, Squad Lifecycle & Smart Terrain Architecture

Initial independent Rust milestone. Reference only: [OpenXRay trader profile selection](https://github.com/OpenXRay/xray-16/blob/dev/src/xrServerEntities/xrServer_Objects_ALife_Monsters.cpp), [character info](https://github.com/OpenXRay/xray-16/blob/dev/src/xrServerEntities/character_info.cpp), and pinned XRF Tools spawn packet/squad structures (existing dependency). No upstream source or retail assets imported.

- Profile constraints use the reference's strict rank/reputation difference below 10. Unused matching candidates precede authored team defaults; explicit identity is preserved. Selection uses deterministic preview hashing, not the retail RNG; the reservation is per import and includes attempted candidates, not a persistent registry.
- Existing squad member server IDs are resolved only against unique packet IDs, without generating replacement members. Ambiguous membership is skipped. Explicit squad smart IDs are resolved against unique terrain packet IDs. Missing references are diagnosed, not invented. Existing synthetic preview IDs and save format are unchanged.
- Exclusive job names can establish an unambiguous home when no explicit assignment exists. Non-random characters with no job wait rather than using invented patrols. This does not implement full original scheduling or generic job suitability.
- Online transition retains accumulated offline time and consumes at most 0.25 simulated seconds per tick. Existing online/offline distances are unchanged.
- Dialogue speaker resolves through the live NPC identity and current localization table rather than unrelated story-object IDs.
- Six new unit tests: profile tolerance/default/exclusion, exclusive home ambiguity, named idle and online catch-up. Not compiled or run.

## Manual validation
Fresh Zaton session on CoP 1.6.02: compare XRAY_CHARACTER_PROFILES, XRAY_SQUAD_LINKS, XRAY_SMART_HOME, XRAY_NPC_NAMED and dialogue names; check original NPC jobs and transitions when leaving and returning to the ship. Partial squads, unknown job conditions, respawn/death lifecycle, cross-level migration, original random population and full Lua schedules remain unresolved. No automatic workflow dispatch.

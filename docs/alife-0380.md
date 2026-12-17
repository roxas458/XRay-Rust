# 0.38.0 — Native Root Motion & Full Character Animation Runtime (experimental)

- Validated net RootMover clip speed supplies bounded per-NPC walk/run pace. Online navigation uses a Rapier capsule sweep to limit motion along each graph edge; no off-graph sliding, path replanning around dynamic obstacles, NPC-to-NPC body collisions or rigid-body simulation. Offline navigation remains graph-only.
- Visual locomotion cadence uses accepted travel distance for valid RootMover clips instead of a fixed nominal speed. This is mean-speed integration, not per-key root translation/orientation playback.
- Named OMF marker crossings can queue explicit anim_mark_<name> rules in the native State Manager; unknown/invalid marks do not produce signals. Only rendered named samples are currently observed; full retail Lua marker handlers remain unimplemented.
- Three new tests authored, not run. Windows x64 remains workflow_dispatch only.

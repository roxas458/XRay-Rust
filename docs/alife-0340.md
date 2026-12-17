# 0.34.0 — Native Animation State Machine & Advanced NPC Life Simulation (experimental)

- Looping named clips use an optional resolved entry, base idle and occasional deterministic background one-shot. The candidate names are limited convention-based probes, not a full import of retail Lua state tables; missing clips never generate a gameplay completion signal. Explicit nonlooping authored clips retain their original completion semantics.
- Save rows retain active variant name and phase; validation checks it against the current authored base and available model clip. Existing format stays readable. Random scheduling cycle count is not serialized. Exit choreography and reservation handoff remain pending.
- Clip discovery considers compatible vacant authored jobs and requests up to 35 clips per model under the existing retained 32 MiB budget.
- Every approximately one second, vacant exclusive Smart Terrain jobs are refilled by stable priority and exact section/home eligibility, without preempting valid occupants. Newly assigned jobs initialize their logic scheme. Cross-terrain simulation and changed-roster save restore remain unsupported.
- Immutable bind-space GPU buffers shared for duplicate model parts; per-part matrices, transform and output remain independent. Extra payload budget still 32 MiB. No measured memory/FPS results.
- Added a bounded CCD-style single-joint aim primitive with hierarchy and input validation. No authored IK chains, collision targets, live foot placement or simultaneous masked overlay are connected yet.
- Four new unit tests authored; no compile or test run here. Windows workflow remains dispatch-only, and no upstream source/game assets imported.

# Unified runtime audit 0.15.0

## Changes
- Reviewed integration points for 0.7–0.14 (world/materials, physics, entities, A-Life, story, inventory, environment, GUI). Checked selected pinned upstream XRF API signatures and egui 0.27.2 compatibility. This is a source review, not a complete compiler audit.
- play-session combines player, items, A-Life, props/door proxies, environment and GUI. Static object preview excludes Item/Npc/Squad in unified mode to avoid duplicated visual instances. Original actor candidate is preferred over multiplayer respawn/geometry fallback and checked by static collision. Story scripts and all.spawn story-specific triggers are still not reproduced.
- Shared estimated mesh/texture budget: each optional scene append respects remaining 384 MiB scene budget and its smaller local cap. Estimates do not include all CPU/GPU transient allocations or caches. No benchmark or measured improvement claimed.
- Focus loss pauses GUI session. Minimized windows do not advance simulation. Sprint requires ground contact, both modifier sides accepted for character control, resets preserve vitals.
- Save format 2 stores crouch and door proxy state. Validates unique door IDs and exact available roster, temporarily applies target door collision states and rolls them back on failed capsule validation. Restores graphics after validated player state. Format 1 deliberately rejected; no migration or retail save compatibility.
- Adds common Lua info aliases (has_alife_info, dont_has_alife_info, actor:has_info_portion); unknown APIs and callbacks remain unsupported. Session drains logged story events rather than accumulating indefinitely. No original quest auto-execution.
- Four new tests authored for scene budget, vitals reset, door validation and Lua aliases. Previous tests are not claimed to pass.

## Manual validation
Windows x64 workflow_dispatch only: resolve dependencies and retain Cargo.lock and dependency tree/duplicates in diagnostics; all-target/all-feature cargo check; base and all-feature tests; release compilation and CLI smoke. No GitHub Actions run triggered by this commit. Lockfile is resolved during the manual workflow; dependency vulnerability/license review remains outstanding. No local or retail build performed. Before calling this an alpha, resolve compiler errors, test startup, graphics/physics, doors, UI, inventory, NPC, sound, save/load, and measure memory on actual game data. Original campaign execution is not yet implemented.

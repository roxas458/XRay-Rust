# 0.35.0 — Native IK System & Full Animation State Integration (experimental)

- Preserves OGF bone names in validated rigs. Exact humanoid Bip01 joint lookup, direct leg chain validation, bounded two-joint CCD and small head/spine yaw. Only nearby standing idle/rest NPCs receive the procedural masked layer. Named sitting/remark states and locomotion are excluded. Both CPU/GPU skinning consume the same resulting palette.
- Local collision ray tests foot contacts within 0.18 m above/below the estimated sole. Steep hits and displacements above 0.14 m are rejected. Ankle offset is estimated from bind pose. No pelvis compensation, foot orientation or authored IK limits yet; retail names/axes must be checked.
- Read-only extraction of quoted motion references from local mounted state_mgr_animation_list scripts (bounded, no Lua execution). Prioritizes existing compatible name probes, still requires exact OMF resolution. Not a complete parser of the retail state graph or animation partitions.
- Existing native save format gains optional NPC graph cycle counters, validated against saved clip IDs. Deterministic background selection no longer depends on transient epoch, so reload preserves scheduling for the saved cycle. Old saves default to zero cycles.
- Reuses hierarchy composition for palette and procedural corrections; caches bind-space ankle heights rather than recomputing the bind hierarchy on each pose; clears stale job schemes on replacement and retains fractional vacancy timer.
- Animpoint exit and reservation handoff remain pending; simultaneous authored clip overlays are not implemented. No original upstream code or assets copied.
- Seven new tests authored, not run; Windows x64 remains workflow_dispatch only.

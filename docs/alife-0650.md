# 0.65.0 — Native A-Life Simulator & Smart Terrain Architecture

Independent Rust implementation. Architecture references: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d, xrGame/alife_group_registry, alife_smart_terrain_registry, alife_graph_registry, alife_schedule_registry, alife_switch_manager. Actual cross-table layout verified against XRF Tools pinned fdf3e918bf42819250881fe12a6335ae63340d9b, graph_cross_table.rs and graph_cross_table_cell.rs. No copied C++ or retail resources.

- Registry-linked population tracks canonical NPC IDs, authored squad origin or startup group origin, initial terrain and live membership/home summaries. Missing canonical bindings are logged, not fabricated. Existing NPC simulation owns position and online state.
- Smart terrain job allocation uses priority-ordered augmenting matching for vacant jobs only, preserving existing valid assignments. This is a Rust allocation policy, not a byte-for-byte recreation of retail Lua job selection. Repeated assignment of the same home no longer resets the job.
- Read single counts and inclusive npc_in_squad ranges, with deterministic seeded preview count and prior eight-member cap. Original random selection, scripted respawn and population schedules remain pending. Generated rosters may differ from earlier versions, so older save compatibility is not guaranteed even though the save schema is unchanged.
- Share the global game graph through Arc. Import each level.ai node's original game-vertex cross-table entry; nonfinite distance, wrong-level vertices and invalid entries are unavailable rather than replaced with nearest points. The packed XRF cells are read by value. Expose global route queries from live NPC graph anchors. These are route planning queries only; actual movement remains local, with no cross-level transfer.
- Existing online/offline hysteresis and admission limits remain. Squad lifecycle, full CALifeSimulator, original Smart Terrain Lua runtime, death/respawn, dynamic object destruction and cross-level transfer are not completed.
- Five regression tests cover count ranges, job matching, the integrated vacancy/refill contract, original cross-table mapping and catalog-linked squad/home projection. No tests run, no automatic workflow dispatch.

## Validation
Manual Windows validation workflow; inspect XRAY_ALIFE_POPULATION, XRAY_OBJECT_REGISTRY, XRAY_SMART_ASSIGNMENTS and XRAY_NPC_LOGIC on a fresh CoP 1.6.02 session. Verify actual NPC identities, home/job occupancy, save/reload and graph mapping. No original gameplay parity or FPS improvement is claimed.

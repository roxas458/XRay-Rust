# 0.74.0 — Native A-Life Simulator & Original Smart Terrain Architecture

Reference: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d; src/xrGame/alife_switch_manager.cpp and alife_switch_manager_inline.h, alife_update_manager.cpp; src/xrServerEntities/xrServer_Objects_ALife.h. Independent Rust implementation using these as behavioral/architectural reference; no original engine DLLs or copied C++.

## Implemented
- A dedicated switching policy derives the online/offline thresholds from original switch_distance and switch_factor in the resolved [alife] section. Invalid/missing parameters retain the previous experimental 80/100 thresholds with authored=false diagnostics. The online entry cap of four per physics tick remains a local budget, not original scheduler parity.
- Decide transitions from one observation before movement; stable NPC identity breaks equal-distance admission ties. Preserve graph route and reset offline movement debt on entry. Only online agents participate in online crowd proxies; offline movement follows the level graph instead of visual-physics crowd proxies.
- Startup simulation.ltx rows require a unique terrain name and unambiguous orientation. Conflicting explicit home assignments are quarantined and excluded from heuristic home inference. Existing squad identities and authored group links are retained.
- Conflicting duplicate job definitions for a terrain/name are excluded; identical duplicates are deduplicated. Existing stable vacancy matching and priority remain.
- Six new regression tests, not run: thresholds/boundaries, budget/order, integrated switch profile, duplicate jobs, startup names, conflicting homes.

## Remaining
Full CALifeSimulator lifecycle, ALife schedule and object switching flags, dynamic squad creation/destruction, faction simulation, cross-level migration, original RNG, exact scripted smart terrain jobs and conditions, population limits, and full save parity. Local graph simulation, 128-agent limit and other existing experimental budgets remain. No full port claim.

## Validation
Manual Windows workflow, then a new Zaton session. Inspect XRAY_ALIFE_SWITCH, XRAY_SMART_HOME, XRAY_ALIFE_START, XRAY_ALIFE_POPULATION and XRAY_SMART_ASSIGNMENTS. Compare online/offline transitions and jobs with OpenXRay on the same retail resources. Confirm NPCs keep identity when leaving/re-entering range. Test save/reload. 0.71–0.74 are not yet verified by compilation; last verified build 0.70.1. No automatic dispatch.

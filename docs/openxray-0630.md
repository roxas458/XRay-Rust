# OpenXRay architecture and systematic Rust reimplementation — 0.63.0

Reference revision: [OpenXRay e973013044fd9afcfa4eb214a811988d14b71a0d](https://github.com/OpenXRay/xray-16/tree/e973013044fd9afcfa4eb214a811988d14b71a0d/src). The source-tree directory inventory is complete at the top level, not a complete class/function inventory. The original C++ is reference-only under THIRD_PARTY_NOTICES.md. Independent Rust code, no copied upstream implementations, no retail assets. XRF Tools remains pinned. Keep wgpu, Rapier3D and LuaJIT.

## Subsystem map
| OpenXRay source area | Existing Rust components | Remaining work |
|---|---|---|
| Common, Include, xrCommon, xrCore | xray-core, xray-vfs | engine services, complete configuration semantics |
| xrEngine, xr_3da | root session, xray-render | unified scheduler, session ownership, transitions |
| xrGame, xrServerEntities | xray-game, xray-alife, xray-upstream | authoritative object IDs, parent ownership, factory, full spawn/release, save and cross-level transfer |
| xrAICore | xray-alife navigation and logic | authored planner, full jobs, squad lifecycle |
| xrCDB, xrPhysics | xray-physics | original collision semantics and dynamic objects |
| xrScriptEngine | xray-script | native object handles, script binder, scheduler, full original modules |
| xrUICore and xrGame/ui | xray-ui | original widget hierarchy, callbacks, HUD and dialog parity |
| Layers, xrMaterialSystem | xray-render, xray-resources | original materials, visibility, lighting, LOD parity |
| xrParticles | xray-render partial effects | original particle system |
| xrSound | xray-audio | sound sources, spatialization, streaming parity |
| xrNetServer, xrGameSpy | no equivalent planned in current single-player gate | deferred |
| dummy, editors, utils | xray-upstream and external XRF tools as appropriate | tooling only; not required for campaign runtime |

## Object lifecycle milestone
References: xrGame/alife_object_registry.cpp, alife_switch_manager.cpp, script_binder.cpp, level_script.cpp. The latter exposes level.object_by_id and the switch manager separates online and offline registration. The Rust implementation is a session-local snapshot projection, not the original object registry or script binder.

- Preserve the existing A-Life movement and admission budget. Centralize its 80/100 m hysteresis rule.
- The xray-game lifecycle tracker validates a bounded complete snapshot, rejects duplicates transactionally, orders removal before registration, and emits deterministic register/online/offline/job-arrival/scheme-change/unregister edges. No duplicate events for unchanged snapshots. Offline before unregister is a design contract of this Rust projection.
- A-Life exports observations. Existing renderer campaign tick consumes the core tracker instead of maintaining its own diff algorithm. Callback queue has explicit bounded overflow failure rather than silent event loss. Events still use snapshots; intermediate transitions between observations are not guaranteed. Save/load clears transient callback state as before.
- level.object_by_id is a partial Lua compatibility entry point, accepts current preview IDs, returns nil for offline/missing NPCs. alife():object can resolve offline NPCs. Does not expose actor, items or arbitrary server entities under their retail IDs.
- Five added regression tests cover lifecycle ordering, atomic invalid snapshot rejection, deterministic scheme events, hysteresis, and online/offline Lua lookup. These are contract fixtures, not a differential execution against OpenXRay. Tests have not been run.

## Migration gates
1. Establish one persistent object-ID namespace mapped to actual all.spawn and runtime allocations; define parent/child attachment and release, story aliases and validation of saved references. Migrate importer, inventory, A-Life and Lua together; do not silently reinterpret existing saves.
2. Implement object factory, stable handles and explicit registration/destruction, then bind script lifecycle with real callbacks and supported game-object classes. Compare trace fixtures against a separately built OpenXRay using owned CoP assets.
3. Integrate squad simulation, original task manager, Lua conditions/actions and actor initialization. Validate original NPC identities, conversations, inventory, save and reload at Zaton.
4. UI, animation, physics, audio and rendering parity: compare identical positions/settings with original installation. Profile on target hardware.
5. Campaign gate: validate level transitions, complete main quest progression, and repeat save/load. No claim of full playability before this gate.

## Validation
Existing manual Windows workflow; no dispatch or local compile. 0.62.2 changes still need validation. This milestone does not repair all outstanding retail NPC/UI/economy issues. Do not remove the working renderer, physics, inventory or formats until their replacement passes behavior tests.

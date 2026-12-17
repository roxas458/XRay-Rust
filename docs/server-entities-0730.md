# 0.73.0 — Native Server Entities & Original Object Factory

Reference architecture only: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d, src/xrServerEntities/xrServer_Objects.h, xrServer_Objects_ALife.h, object_factory.cpp and src/xrGame/alife_object_registry.cpp. Independent Rust implementation, no copied C++ or original engine DLLs.

## Implementation and boundaries
- Shared ObjectFactory constructs authored and supported generated metadata from canonical IDs. One decoded AlifeClass mapping is used by inventory and A-Life import, keeping level-local all.spawn indices and packet/story aliases distinct. It is not a full CLSID constructor registry.
- Preserve immutable authored parent/origin; runtime item ownership remains authoritative in Inventory. Resolve the actual parent against the typed canonical registry and expose it independently through Lua xray.object_record. Ground items have no runtime parent. Missing or ambiguous owners are unresolved, not guessed.
- Atomic registration of initial generated supplies with validated typed owners and total record budget. The catalog is unchanged on failure.
- Runtime NPC unregister edges remove bindings; placed records remain for authored metadata. Generated records are removed and IDs retired within this session, avoiding reuse of stale generated handles. Reject generated removal with remaining authored children or origin references. Does not implement dynamic simulation spawning/destruction or general physics/script destruction.
- Four fixtures: retired IDs and placed record retention, atomic supply batch, live parent vs authored parent across transfers, Lua owner snapshot. Tests not executed.
- No network protocol, server authority, remote actors, cross-level identity, full CSE_Abstract/CSE_ALifeObject/CSE_ALifeDynamicObject inheritance or packet serialization. This is a foundation for later implementation, not a complete OpenXRay port.

## Validation
Manual Windows workflow; run workspace tests and then fresh Zaton session. Verify actor, named NPCs, trading, supply registry, Lua diagnostics, pickup/drop, save/reload, no unexpected unregister events. Previous verified CI is 0.70.1. 0.71.0 and 0.72.0 not separately validated. No automatic dispatch. Keep XRF Tools, wgpu, Rapier3D and LuaJIT.

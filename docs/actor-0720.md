# 0.72.0 — Native CActor & Original Game Initialization

Reference: OpenXRay e973013044fd9afcfa4eb214a811988d14b71a0d, src/xrGame/Actor.cpp, ActorCondition.cpp, Actor_Network.cpp, InventoryOwner.cpp; src/xrServerEntities/xrServer_Objects_ALife_Monsters.cpp. Independent Rust implementation of a bounded subset, no engine DLLs or original game assets.

## Implemented
- xray-game::actor: validated LTX-derived jump speed, signed standing power, walking/jumping power, weight and acceleration coefficients, walk/sprint hysteresis. Existing Rapier player uses these when the complete supported profile is present. Missing/invalid data logs fallback rather than inventing original values. Movement speed, acceleration, air control, health modifiers and original actor condition beyond power remain preview.
- Import inventory capacity from actor inv_max_weight, else existing inventory max_weight. Preserve packet money; use authored section money only if trader packet is absent. Existing authored supply import remains active; no fake starting gear or money. Validate inventory actor identity against canonical placed object.
- Lua actor id uses a unique authored packet alias only, canonical_id uses the registry namespace, section uses actual authored actor section. Keep existing diagnostic behavior where no retail catalog is present.
- Controller reset preserves installed profile; restore reconstructs power hysteresis from saved stamina (not exact latch persistence). No save-format bump; changed inventory roster may invalidate older saves.
- Four new regression tests: condition arithmetic, hysteresis, invalid profiles and Lua actor identity.

## Not yet implemented
Complete CActor lifecycle, original initialization script binder and new-game script graph, authored initial equipment slot placement, all original inventory initialization, damage/health/satiety effects, exact movement/physics parity. Do not call the complete subsystem ported. Verify original starting inventory and money in a fresh session. No fake quest completion.

## Validation
Compile Windows x64 and run the full workspace tests. Use a new save base. Compare XRAY_ACTOR_CONDITION, XRAY_INVENTORY_ACTOR and XRAY_INVENTORY_SUPPLIES with the previous run; check movement, stamina, jump, save and reload. Compare authored coefficients and behavior with OpenXRay on owned retail resources. No automatic dispatch.

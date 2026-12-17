# 0.71.0 — Native Character Catalog & Original XML Compatibility

Reference only: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d, src/xrServerEntities/character_info.cpp (CCharacterInfo) and specific_character.cpp (CSpecificCharacter). These bind profile IDs and specific character definitions to name, visual, supplies, dialogue and NPC configuration. Independent Rust implementation; no copied C++ or retail assets.

## Evidence
0.70.1 Windows CI run 50072387327 succeeded. A user Zaton session on GOG CoP reported three character XML parse failures (Zaton, Jupiter, Pripyat), 40 resolved and 30 unresolved human NPC profiles, zero named rendered NPCs, zero player supplies and money, zero trade policies and zero executable actor machines. This is partial runtime evidence.

## Implemented
- One immutable catalog per mounted Installation, shared by character visuals, identity, dialogue and supply import. Conflicting specific records are excluded across consumers.
- Remove complete XML comments before gameplay include processing; count invalid decorative comments. Preserve CDATA and processing instructions, reject unterminated tokens, retain strict structural validation.
- Exact character IDs take priority over aliases for supplies and dialogue; ambiguous aliases cannot substitute a different character.
- Unique root actor lookup independent of optional packet alias; attached items and other holders retain existing packet identity checks.
- Four regression fixtures; not run yet.

## Acceptance
Manual Windows build and all-feature tests. New save slot: inventory roster may differ. Compare XRAY_CHARACTER_XML_RECOVERY, XRAY_CHARACTER_CATALOG, XRAY_NPC_NAMED_RENDER, XRAY_NPC_DIALOGUES, XRAY_INVENTORY_ACTOR and XRAY_INVENTORY_SUPPLIES with 0.70.1. Check named NPC appearance and conversations.

Remaining: configured profile-file ordering, original character RNG and selection, generated trader inventories, original actor startup equipment and money, full Lua binder/task manager, UI and renderer parity. No full character subsystem or campaign parity claim. Preserve Rust, XRF Tools, wgpu, Rapier3D and LuaJIT. No original engine DLLs. No automatic build dispatch.

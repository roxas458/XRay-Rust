# 0.60.0 — Original Story NPC & Skadovsk Gameplay Reconstruction

Initial source milestone; no proprietary assets or upstream code bundled. Architectural reference: OpenXRay specific_character.cpp and character_info.cpp; original mounted XML/LTX and existing XRF dependency. Timer syntax reference: https://xray-engine.org/index.php?title=Настройка_логики_(Зов_Припяти).

- Resolve unique authored story IDs to the actually imported NPC, preserving the existing preview ID namespace; duplicate or unresolved story references remain unavailable.
- Explicit trader spawn entries use the same placed-object index as the inventory importer. In live sessions require the linked online actor and its current position; use its localized name. No invented stock, prices, balances or new holders. Existing preview economy remains approximate.
- Read original mechanic_mode and npc_config from the specific-character XML. Mechanic metadata is not a functional repair system.
- Lua read-only character_specific_id/is_mechanic and project-specific xray.story_npc(story_id), returning nil when unresolved/offline. No automatic arbitrary script startup.
- Support simple on_game_timer branches in game seconds; sample the existing weather clock, handle midnight wrap and reject large discontinuities. Game-age is session transient and resets on loading; save format unchanged. This is not a complete retail schedule.
- XRAY_STORY_NPC_LINKS and XRAY_STORY_NPC_AUDIT list named identity, job, scheme, dialogue count and mechanic/config metadata for actual imported NPCs.
- Four new unit tests: game timer wrap, game timer parsing, story NPC lookup and moved trader access. Not compiled or executed.

## Manual Windows validation
Use the existing workflow_dispatch Windows x64 workflow, then test a fresh retail CoP 1.6.02 Zaton session. Inspect the original identities of Beard, Owl, Cardan and Sultan, jobs, models and dialogs individually. Check online trader access and localized partner names, and test a mounted game-time transition. Do not equate imported counts with verified individual behavior. No local retail assets available here; named individual quest logic, full original Lua conditions/actions, stock/economy rules, repair/upgrades and complete schedules remain pending. No automatic workflow dispatch.

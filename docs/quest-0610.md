# 0.61.0 — Original Quest Runtime, Lua Conditions & Gameplay Events

Independent Rust extension; original resources remain mounted locally. No copied retail scripts or assets. The existing native info operations and Lua global bridges are reused.

- Import declared info_portion IDs from mounted gameplay XML files; declarations do not grant flags. Retain task status_functor metadata for diagnostics only. Includes not fully expanded by this new catalog; missing IDs do not prohibit valid script-created flags.
- Recognize explicit has_alife_info/dont_has_alife_info and give_info_portion/disable_info_portion aliases in the native actor branch parser. Unknown callbacks still reject their branch list; this is not full xr_conditions/xr_effects compatibility.
- Apply dialog-level info effects once on successful entry, along with phrase effects in the same native story transaction.
- Lua project-specific xray.info_declared and xray.story_npc_signal bridge declarations and resolved NPC IDs. Signal delivery still requires a matching active native scheme rule.
- Store NPC game-time ages in the optional npc_game_timers field of format 2 saves. Validate against saved active states before restore. Old saves default to zero game-time ages; retail saves remain unsupported.
- Six new unit tests: info aliases, unsupported fallbacks, dialog entry rollback, Lua story signal, timer restoration and legacy field.

## Static review and manual validation
Reviewed relevant 0.57.0–0.60.0 source paths for story ID mapping, named job matching, dialogue effects and timer restoration. Not a complete repository audit. No compiler/test run or workflow dispatch. Original retail data is not available here, so no individual quest behavior is verified.
Before a release, run the manual Windows x64 workflow and check compilation, tests, Zaton named NPCs, dialogue info changes, quest progression, and save/reload during an on_game_timer state. Full original task manager/status callbacks, xr_conditions/xr_effects, arbitrary Lua bindings, original economy, repair and cross-level A-Life remain incomplete.

# 0.59.0 — Original NPC Behavior, State Manager & Lua Integration

Initial non-combat Rust state projection milestone. Reference only: [XRF Tools condlist representation](https://github.com/xray-forge/xrf-tools/blob/fdf3e918bf42819250881fe12a6335ae63340d9b/crates/xrf-ltx/src/condlist/condlist.rs), existing mounted LTX/OMF resources, and OpenXRay character architecture. No upstream or retail source copied.

- Initial remark states retain no movement route. Bookkeeping anchors refer to existing terrain nodes; they cannot be selected as generic patrols.
- Discover named NPC animation requests using the same matching policy as exclusive jobs.
- Import ordered simple condlist branches for on_info/on_timer/on_signal with info-presence conditions and state destinations. Unsupported whole rule groups are omitted and counted, never converted into unconditional branches. This is a partial projection, not full original semantics; other supported rules may still run.
- Lua session object methods read the authored name key, community, rank, reputation, active scheme and state age. Missing values return nil; no character mutations or automatic script startup. Scheme methods are project-specific preview extensions.
- On interaction, an explicitly false Lua dialogue predicate allows trying the next candidate for the same speaker; execution errors still stop. No silent speaker substitution or retry after action errors.
- Six new unit tests covering initial state, named animation discovery, condlists and Lua metadata. Not run.

## Validation
Fresh CoP 1.6.02 session in Zaton: inspect XRAY_NPC_SCHEMES, unsupported_rule_groups, XRAY_NPC_LOGIC and original OMF clip resolution. Verify stationary actors, authored transitions and dialogues. Full state manager, original game-time schedules, Lua predicates/effects in LTX, dialogue-level effects, complete retail callback compatibility and full scripted interactions remain pending. No changes to the save format, no workflow dispatch or compilation.

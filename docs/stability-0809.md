# 0.80.9 — Advanced Original UI, Save System & Runtime Stability

Source-only review; no compilation, test execution or retail session.

- Validate story payloads and duplicate campaign timers at the save-format boundary. Require saved NPC animation and exit records to refer to the matching logic state, and reuse bounded roster sets.
- Preflight actor zone sampling before mutating player/door state. Use the same authored animation variant classification for validation and restoration. Keep format 2 and optional legacy fields.
- Clear stale save names and thumbnails after successful replacement in either save action; refresh slot labels and schedule a new thumbnail. Metadata errors are distinct from save-file replacement.
- Repair disabled menu focus, fallback overwrite confirmation on slot changes, invalid save slot admission, filtered PDA task selection, invalid map pan state and bitmap font height checks. Ignore empty localization values.
- HUD holder markers use live holder positions. Reconcile UI state after action-induced screen changes.

Six new regression tests cover story/timer validation, NPC record consistency, map recovery, invalid slot admission, sidecar cleanup and actor sample preflight. Existing exit/cycle test fixtures now include their required saved NPC logic.

## Pending
Native format is .xrsave, not original retail .sav. Full cross-level player transfer is still not implemented; incompatible level/weather saves remain rejected. No real-game font/translation parity, exhaustive restore transaction guarantee, GPU memory profiling or full campaign completion is claimed. Consolidated validation remains 0.81.0.

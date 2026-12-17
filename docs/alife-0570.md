# 0.57.0 — Original A-Life Architecture & Native NPC Reconstruction (initial source milestone)

Reference only: [specific character XML architecture](https://github.com/OpenXRay/xray-16/blob/dev/src/xrServerEntities/specific_character.cpp) and [character info architecture](https://github.com/OpenXRay/xray-16/blob/dev/src/xrServerEntities/character_info.cpp). Independent Rust implementation; no source or retail assets imported.

- Retain the selected character's specific/profile IDs, name localization key, community, rank, reputation, authored visual and random/default flags in the A-Life simulation.
- Exclude no_random characters from generic class pools. Conflicting metadata records are discarded. Explicit spawn identity does not silently resolve to a different character.
- Prefer the selected authored character model; keep the explicit spawn visual if the identity has no resolved model. Do not select unrelated profile dialogues for an unresolved explicit ID.
- Prioritize non-random characters in the existing bounded rendering slots. No increase to mesh or memory budgets.
- Diagnostics: XRAY_NPC_CHARACTER_DATA, XRAY_NPC_NAMED, XRAY_NPC_NAMED_RENDER.
- Added two unit tests for metadata eligibility and localized name lookup. Not run.

This is not full original A-Life. Original rank/reputation selection tolerances, mutable relations and faction IDs, exact profile random/default selection, spawn squad lifecycle, full smart jobs and original Lua bindings remain pending. The name lookup helper is not yet wired to UI labels. Existing save format and synthetic preview IDs are unchanged. No retail validation, compilation or workflow dispatch performed.

## Manual Zaton validation
Use the existing Windows x64 manual workflow when ready. Load an original CoP 1.6.02 installation, start a fresh session in Zaton, and inspect named diagnostics for the Skadovsk characters. Compare resolved models, names and dialogues with the original game. Report missing records and jobs; do not assume their identities or exact behavior from a successful import count.

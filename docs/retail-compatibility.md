# 0.15.3 retail compatibility

Local 0.15.2 validation confirmed the first rendered frame and successful original spawn loading. It also exposed zero simulated NPCs, missing materials, XML entity errors and unresolved audio references.

- Import authored starting squad assignments from misc/simulation.ltx and local regional squad descriptions, using valid smart terrain anchors and distinct linked AI nodes. Exact character profile visual IDs are read from local gameplay XML. This is a bounded startup preview, not execution of retail simulation scripts, job selection, respawn or story callbacks. Some squads and profile class-based random selections remain unsupported.
- Placed props can resolve missing visuals through system.ltx; additional authored physical object classes are included. Door proxies remain approximations.
- Texture budget is distributed across batches rather than exhausting it in lexical order. This reduces budget-triggered white fallbacks at the cost of texture resolution. Foliage shader name fallback, explicit script base samplers and lightmap lookup improve the preview; actual texture/alpha correctness must be tested. No complete original shader implementation.
- String tables retry invalid literal ampersands, preserving valid entities, comments and CDATA. No changes to original files; structural XML errors still fail.
- Canonical sound names, unique failure counts and specific diagnostics. Cache capacity and unsupported/oversized clips can still prevent playback. No replacement audio is invented.
- Improve two-sided diffuse preview, avoid redundant pipeline sets and refresh menu layout. No performance benchmark claimed.
- Seven new tests authored. No CI or local compile performed for 0.15.3; no interactive verification. Windows x64 artifact definition updated; workflow_dispatch only, no automatic push trigger. Original resources and local hardware details are not committed.

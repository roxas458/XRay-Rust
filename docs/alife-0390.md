# 0.39.0 — Native Character Physics & Advanced A-Life Integration

- Online NPCs have swept capsule proxies with fixed 0.28 m radius / 1.78 m height. Static and enabled object collision sweeps remain in Rapier3D; NPC-to-NPC separation is a conservative Rust horizontal query with vertical overlap filtering. Sequential movement updates the current proxy position after each actor. No physical impulses, persistent Rapier rigid bodies or player collision yet.
- Blocked online actors may search an alternate authored directed graph route, excluding the blocked edge. Up to two bounded searches per tick; partial edges backtrack on their existing segment before taking an alternative. No teleportation, arbitrary off-graph steering or guaranteed resolution of deadlocks.
- Two tests authored, not run; manual Windows workflow retained.

- Sampled monotonic root displacement curves (up to 90 retained pose samples) drive online route travel and render phase via accepted distance. Nonmonotonic/sideways clips retain mean-speed fallback. No root rotation or exact raw-key playback. Shared Arc curves avoid per-NPC sample duplication; rotating movement order and throttled reroutes reduce fixed ordering bias.
- Two additional tests authored for sampled curves and collision-limited phase.

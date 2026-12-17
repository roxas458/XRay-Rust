# 0.40.0 — Native Character Controllers & Dynamic Physics Runtime (experimental)

- Persistent collider handles keyed by online NPC ID in Rapier3D, removed on offline transition or reset. Player capsule is synchronized and excluded from its own queries. NPC sweeps see the player; NPC-to-NPC separation still uses the current A-Life swept proxy rather than stale registry positions.
- Local gravity and ground support adjust physical/render feet within 0.30 m of the authored graph anchor; IK, CPU and GPU skinning use this position. Raycasts exclude character capsules. Grounded graph sweeps allow bounded stair/slope corrections; not free 3D movement, ladder traversal or dynamic rigid bodies.
- Save load clears stale character colliders. Optional native motion rows preserve ordinary directed-edge progress, route goal and compatible root-curve distance; remaining route rebuilt from authored links. Backtracking/special exits retain anchor-only or existing exit save behavior. Physical contacts are re-derived after load.
- Short-arc yaw smoothing for graph movement and root-yaw extraction from original retained samples (diagnostic metadata only; no authored rotation applied to world direction).
- Six new tests authored, not run; manual Windows workflow retained.

- Static audit: checked pinned Rapier 0.22 query/collider signatures, save constructors and call sites; explicitly typed GPU readback buffer helper parameters. Fixed premature job-arrival reporting between nodes, online catch-up sweeps and per-tick turn budget; door closing now checks registered NPC capsule bounds. Eight total new tests authored. No compilation, test execution or retail validation performed.

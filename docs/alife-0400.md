# 0.40.0 — Native Character Controllers & Dynamic Physics Runtime (experimental)

- Persistent collider handles keyed by online NPC ID in Rapier3D, removed on offline transition or reset. Player capsule is synchronized and excluded from its own queries. NPC sweeps see the player; NPC-to-NPC separation still uses the current A-Life swept proxy rather than stale registry positions.
- Local gravity and ground support adjust physical/render feet within 0.30 m of the authored graph anchor; IK, CPU and GPU skinning use this position. Raycasts exclude character capsules. Grounded graph sweeps allow bounded stair/slope corrections; not free 3D movement, ladder traversal or dynamic rigid bodies.
- Save load clears stale character colliders; existing anchor-based format unchanged in this commit.
- Two new tests authored, not run; manual Windows workflow retained.

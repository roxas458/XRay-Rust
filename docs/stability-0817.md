# 0.81.7 — Advanced NPC Behavior & A-Life Stability

## Implementation
- Explicit jobs and incidental patrols try up to four authored outgoing alternatives, in authored order, with a total 12,000-node search budget. A failed target is not committed; terminal patrols wait rather than wander.
- Walk/run hysteresis: switch to run above 28 m when walking, back to walk at 22 m or less. Initial threshold remains 25 m. Replanning resets root-motion phase and distance. Finished patrol and job routes preserve their behavior during the endpoint pause.
- Completed entry/background clips carry remaining bounded frame time into the idle loop; non-finite crossfade time is ignored.
- Nearby live NPCs and traders require a clear torso-height ray and existing three-meter distance check. Static geometry and enabled objects can occlude interaction; character collision proxies are excluded. Static inventory holders retain distance-only checks. Stale dialogue choices are hidden, and committing a choice after losing reachability finishes the session without applying its effects. Invalid dialogue graphs are excluded from candidates; predicates and effects retain their existing transaction path.

## Regression fixtures (not executed)
- Patrol skips unreachable branch, waits at terminal node.
- Walk/run hysteresis.
- Entry animation carries remaining frame time into idle.
- Enabled/disabled door changes interaction ray result; invalid input rejected.

- Malformed dialogue binding does not shadow a valid authored alternative.

## Deferred validation
No automatic build, test execution or new CI invocation in this release. At 0.82.0, compile the viewer and headless workspace, run the existing and new tests, then validate real imported navigation, dialogue, trading and save/load in a level. Current simulation remains bounded and level-local; this is not a complete recreation of proprietary game behavior. Interaction ray is a single torso-height approximation, not full visibility simulation.

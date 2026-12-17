# 0.80.7 — Advanced Physics, Collision & Audio Stability

Source-only review. No build, test execution or device profiling.

- Reject obstructed NPC contact candidates; retain the last clear contact when possible, otherwise remove the invalid registry entry. A-Life remains graph-authoritative; blocked visual contacts do not rewrite navigation coordinates.
- Reject reversed overlap boxes and invalid crowd coordinates, keep exact swept fractions, normalize oversized movement input without squared-length overflow.
- Synchronize the player collider immediately after either restore API; add explicit removal of obsolete object proxies with query/support invalidation.
- Validate cache insertion budgets, reject silent and out-of-range spatial playback requests before voice/emitter allocation, and use bounded stack scratch storage for cached ambient variants.
- Clamp weather endpoints and local fog coefficients before interpolation/accumulation; cap elapsed ambient fallback time and reject non-finite observer/yaw/volume input.

Eight regression fixtures cover object proxy removal, reversed bounds, obstructed NPC contacts, restored player proxy, invalid crowd coordinates, spatial range admission, cached ambient variants and extreme weather inputs.

## Remaining work
Rapier kinematic contacts and axis-aligned object proxies are not full retail ODE rigid-body parity. No automatic object-proxy removal caller was added; the API is available for future lifecycle integration. No audio occlusion/material transmission or measured CPU/memory improvements are established. Run manual Windows validation and original-game movement, doors, stair/level transitions, footsteps, spatial audio and weather tests at 0.81.0.

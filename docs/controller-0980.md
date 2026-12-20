# 0.98.0 — Advanced Character Controller & Physics Architecture

## Scope and reference

Reviewed the separation of character position, velocity, contact information and interpolation in OpenXRay's [PHCharacter.h](https://github.com/OpenXRay/xray-16/blob/6ed63c076168a0763c57822ff9ed9982554be636/src/xrPhysics/PHCharacter.h) and [PHSimpleCharacter.h](https://github.com/OpenXRay/xray-16/blob/6ed63c076168a0763c57822ff9ed9982554be636/src/xrPhysics/PHSimpleCharacter.h). Rapier 0.22's native character-controller interface remains in use. This patch is a generic Rust implementation, not a translation of the C++ controller, a gameplay-equivalence claim or an ODE replacement.

## Generic controller

- `xray-physics::controller::ControllerConfig` validates acceleration, braking, slope limits, stair height/width and snap distance. Tuning is available via the Player getter/setter and survives resets.
- Initial independent defaults: ground acceleration/braking **30/42** world units/s²; air acceleration/braking **8/2** world units/s². Existing walk/run/crouch speed constants, slope defaults (45/50 degrees) and step dimensions (0.30/0.20, snap 0.18) are retained from this repository, not inferred from OpenXRay. These values require tuning after testing.
- Persistent planar command velocity approaches the target using the fixed tick, with distinct ground/air acceleration and braking. Collision-resolved displacement constrains subsequent command velocity and prevents storing an unfulfilled request against a wall. Movement gates remain effective; invalid and excessive displacement is rejected.
- Stair assistance needs a supported nonascending pose and nontrivial horizontal motion. Ground snap needs support and nonascending motion. Rapier remains authoritative for sweeps, slopes and grounded state.

## Presentation and animation

- The physics session records two consecutive authoritative poses and interpolates feet and eye height by the existing fixed-step clock phase. There is at most one fixed-tick latency, with no extrapolation.
- Startup/reset/restore/teleport discontinuities snap history and clear stale kinematics where appropriate. Pause snaps only presentation, preserving simulated velocity. Motion epochs let the visual animation reset on discontinuities. The existing save payload format is unchanged; newly introduced transient velocity is not persisted.
- The camera and player body/shadow share the same presentation pose at draw time. Gameplay position, collision proxies, spatial interactions and save data continue using authoritative feet.
- Idle/walk/run selection uses measured horizontal speed after a fixed physics step, not render-frame displacement. No new animation clips, original game animation graph or game-specific movement behaviors are introduced. A paused unchanged player visual avoids repeating skinning uploads.

## Spatial queries and diagnostics

- Shared local downward support query with finite-value validation and optional material ID, excluding character proxies. Cache both hits and misses by exact feet, collision-world identity and geometry revision. Material properties remain looked up from the currently installed library. Enabled/disabled object changes invalidate the cache automatically.
- Added finite/bounds validation for capsule-clearance and spawn/ground queries. No change to world format readers.
- `XRAY_CHARACTER_MOTION` reports measured horizontal and vertical speed, grounding, support cache counts and presentation offset. Cache count is diagnostic, not measured performance improvement.

## Verification and limitations

28 new tests authored (12 controller/pose tests, 5 support-cache tests, 11 synthetic session integration tests); existing player-motion selection test revised. Include invalid input/parameters, air vs ground response, braking, walls, a synthetic low step and incline, fixed step frame partitioning, teleport/restore, interpolation, cache reuse and geometry invalidation. The staircase/ramp and all other tests remain unexecuted.

Interpolation is a visual linear path between resolved endpoints, not an additional swept capsule; visual clipping and latency require runtime validation. Controller response defaults and animation thresholds are experimental. A-Life movement, original gameplay behavior, full rigid-body dynamics and animation-graph parity are not changed by this patch. No external dependency versions changed; no build or test run, no performance claim. Existing Windows workflow definitions unchanged.

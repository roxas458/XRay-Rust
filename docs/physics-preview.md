# Physics preview 0.8.0

- CFORM v4 uses XRF's pinned geometry reader after checking the flat file header, exact length and bounded counts. Original vertices and face indices form a fixed Rapier triangle collider, with zero-area faces removed. All static CFORM faces are currently treated as solid; no gamemtl.xr passability/material filtering.
- Rapier 0.22.0 is selected and its pinned API inspected. The controller performs capsule sweeps with a 60 Hz simulation, slope limits, wall sliding, ground snapping, stair autostep, gravity, jump, crouch and standing clearance. The world is static; no rigid-body dynamics or interactive physics.
- First-person camera follows capsule feet plus eye height. Looking is independent of horizontal walking. Falling below the map resets to the chosen spawn. The free-camera viewer remains separate.
- Optional level.game respawn positions are tested with a downward ray and capsule clearance. They are not necessarily safe story spawn locations. Fallback samples collision bounds from above and can land on roofs or other unintended surfaces. No all.spawn parser yet.
- Stairs and slopes are supported by the controller configuration but require retail validation. Vertical ladder climbing needs ladder identification and is deferred.
- Nine new tests cover synthetic collision validation, grounding, walking, wall contact, jump, crouch and reset. No compile or test run for this update. Existing 0.7.0 remains unvalidated too.

Manual validation: run check-physics against a legitimate local game installation, then play-world. Inspect feet position, ground flag, slopes, wall contacts, crouch and jump. Build with the manual-only Windows x64 workflow. No automatic builds or new game assets.

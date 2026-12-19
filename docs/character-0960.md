# 0.96.0 development: character rendering

First integration patch: reject GPU skinning targets lacking storage usage and nonfinite rest positions; fall back to rest position for nonfinite accumulated deformation; clear invalid IK contact state. Existing CPU fallback, OGF/OMF readers, NPC animation graph and shadow vertex path remain intact. Added invalid-contact regression test. No build or test run. Third-person player model, original animation parity and attachment integration remain outstanding. Workspace version unchanged.

## Chase camera integration

F6 toggles a collision-limited third-person camera in player mode. Default first-person behavior is unchanged. The render camera position is used for lighting and visibility; gameplay eye and movement remain authoritative. Camera uses a center ray (not a swept sphere), with eight bounded bisection steps and a 0.15 m clearance. Added regression test. Player body and equipment are not yet instantiated; this is camera integration only. No build or test run.

# 0.96.0 development: character rendering

First integration patch: reject GPU skinning targets lacking storage usage and nonfinite rest positions; fall back to rest position for nonfinite accumulated deformation; clear invalid IK contact state. Existing CPU fallback, OGF/OMF readers, NPC animation graph and shadow vertex path remain intact. Added invalid-contact regression test. No build or test run. Third-person player model, original animation parity and attachment integration remain outstanding. Workspace version unchanged.

# 0.32.0 — Native Skeletal Animation & Advanced NPC Behavior

XRF pinned revision APIs verified: VisualMotionBaker returns model-space renderer-space bone transforms, VisualBone provides parent_index and bind_transform, and VisualSkin supplies four indices and weights per vertex. No upstream source copied.

- Native rig reconstructs parent-relative rigid transforms, validates hierarchy/weights and builds inverse bind matrices. Interpolates translations and quaternion rotations, recomposes the hierarchy and applies original weighted CPU skinning. Coordinates are mirrored back to engine space.
- NPC animation assets prefer shared skeletal keyframes rather than pre-skinned vertices. Up to 90 sampled keys per motion, 256 bones, 19 requested clips per model and shared 32 MiB retained animation/rig budget. Legacy pre-skinned fallback remains for unsupported rigs. Missing named clips do not emit completion events. Existing playback and save phase semantics remain.
- Both within-clip interpolation and crossfade blend local joint rotations before skinning. No GPU skinning, original IK, animation layers, or exact native state manager. CPU performance and retail output have not been measured. Original animation events are still limited to previously supported signals.
- Three source tests cover bind identity, parent rotation and invalid hierarchy/influences. Not executed. Animpoint entry/exit, randomized actions, job redistribution, full binder and additional save fields are still pending. Windows workflow remains manual-only.

# 0.38.0 — Native Root Motion & Full Character Animation Runtime (experimental)

- Validated net RootMover clip speed supplies bounded per-NPC walk/run pace. Online navigation uses a Rapier capsule sweep to limit motion along each graph edge; no off-graph sliding, path replanning around dynamic obstacles, NPC-to-NPC body collisions or rigid-body simulation. Offline navigation remains graph-only.
- Visual locomotion cadence uses accepted travel distance for valid RootMover clips instead of a fixed nominal speed. This is mean-speed integration, not per-key root translation/orientation playback.
- Named OMF marker crossings can queue explicit anim_mark_<name> rules in the native State Manager; unknown/invalid marks do not produce signals. Only rendered named samples are currently observed; full retail Lua marker handlers remain unimplemented.
- Short-lived world-space foot locks recheck current collision surfaces and release on swing, drift, timeout, or missing contact. They are approximate, not exact authored contact curves.
- Optional save rows preserve visible/pending partial-channel clip, phase, loop, weight and incoming flag. Validate against available model clips/masks; restore on next visual assignment. Epoch is rebased to restored state; full-body fades and IK locks are not serialized. Older saves default to empty rows.
- Skip zero-weight joint interpolation in CPU mixing; shared GPU skinning remains unchanged.
- Explicit named nonlooping FX clips may use a validated target bone/subtree mask and a bounded preview envelope based on OMF power and blend rates. NoMix, automatic FX triggering and full original FX blend semantics remain unsupported. OpenXRay is an architecture reference; no C++ source copied.
- Seven new tests authored, not run; existing channel test extended. Windows x64 remains workflow_dispatch only.

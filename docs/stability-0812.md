# 0.81.2 — Native Skeletal Animation & T-Pose Fix

Source-only continuation of 0.81.1. Retail 0.81.0 showed 15 of 24 slots missing idle, six skeletal models and 18 legacy models. Exact import failure reasons of those assets remain unmeasured.

- Match packed and motion skeletons by unique case-insensitive names; reorder baked transforms and remap FX targets. Reject missing/duplicate names; no cross-skeleton retargeting.
- Normalize valid near-unit skin weights (sum 0.8–1.2), retain zero-weight vertices and reject invalid active indices.
- Retry up to four original auto-clip candidates, reject FX for automatic locomotion, adapt sample counts (up to 60) to available memory, bound attempted bone work. Prioritize idle and current authored states.
- Hold the first available walk/run pose when idle is missing; this is not a genuine idle cycle. Missing movement slots can use another original locomotion clip. Failed layered palettes fall back to the base; invalid individual layers no longer discard it. Reject nonfinite GPU palette input. No new shader layout.
- Log missing idle by actor/model and remapped bones. Four regression fixtures cover fallback slots, bone names, sample budgets and skin weights.

Validation in 0.82.0: compile and execute tests; reproduce Skadovsk NPC poses, inspect XRAY_NPC_IDLE_MISSING, XRAY_NPC_BONE_REMAP, XRAY_SKELETAL and clip timings; compare CPU/GPU deformation and load times. Assets without any compatible clip may still show bind pose. Complete original state library, background model streaming, measured speedup and actual T-pose elimination are not established. No build/test launched.

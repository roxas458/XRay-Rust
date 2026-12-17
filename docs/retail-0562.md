# 0.56.2 — Retail Lighting, Materials & Advanced NPC Behavior

## Quality policy
Do not lower default texture resolution, view distance, LOD thresholds, render resolution, shadow resolution/budgets, lighting quality or HDR effects to improve FPS. 0.56.1's aggressive LOD flag is an optional experiment and is not enabled by default; leave it off for fidelity validation. Existing quality modes are retained. The test laptop is not the visual target for all hardware.

## NPC identities and original dialogue
- Preserve the specific-character ID together with its authored visual, including deterministic class selection. Exact spawn visuals and explicit specific-character records are retained. Single explicit profile aliases resolve to the original character; no fabricated dialogue names. Register the same identity for Smart Terrain job matching and dialogue import.
- Accept exact check_npc_name predicates with explicit true/false condlist suffixes, rejecting unsupported compound predicates. Drop profile bindings of unplaced agents. Log XRAY_NPC_IDENTITIES and XRAY_NPC_DIALOGUE_RESOLUTION. Unsupported Lua conditions/actions remain blocked; full original dialogue progression and generic dynamic smart jobs remain incomplete.
- Reuse stationary grounded NPC contacts while the graph anchor and non-character collision revision are unchanged. Object insertion/enable changes invalidate contacts. No reduced collision update rate for moving or airborne NPCs. Do not rebuild broadphase for repeated unchanged object-enable requests.

## Lighting, materials and rendering
- Pass original material-name metal hints through the numeric world batch IDs to the existing optional legacy PBR approximation; this is not authored metallic/roughness map decoding.
- Discard the same alpha-tested fragments before detail/normal texture reads; skip light/shadow evaluation only when diffuse/cone contribution is zero. Skip wetness/puddle calculations when their factors are zero. Opaque shadow casters no longer sample alpha; cutout silhouettes use the unchanged threshold. Skip disabled shadow passes (active layers are still cleared), precompute sort distances with deterministic original order for ties. No reduction of shadow map size or triangle budget.
- Deferred camera inverse computed once per frame and cached SSAO configuration. Skip camera sector ray when neither portal culling nor diagnostics is enabled.
- Batch original bitmap font glyphs into one mesh; retain identical rectangles and color.
- New regression checks cover profile identity preservation (updated test), accepted exact NPC-name condlist and invalidation of stationary contacts. Source-level changes only; shader and Rust compilation not executed in this revision.

## Manual validation
The last verified retail build is 0.56.0, with 24.0–34.1 FPS interval reports and 32.58 ms cumulative GPU scene time at 1920x1027 Deferred + HDR. 0.56.1 has not been validated; see [0.56.1 notes](retail-0561.md). No new FPS, RAM or graphics quality measurement for 0.56.2. Test the accumulated revisions at the same renderer, resolution, quality, weather and route; start a fresh session. Check terrain, lighting, cutout silhouettes, shadow transitions, pause art, model diversity and actual dialogue gates, and compare CPU/GPU timing. Do not claim exact retail lighting or dialogue parity until verified. No automatic workflow dispatch. Use the manual Windows x64 validation workflow if ready; expected artifact XRay-Rust-0.56.2-Windows-x64-experimental.

# 0.81.9 — Full Integration & Pre-Build Audit

## Scope and status

Source-only review of the 0.81.1–0.81.8 series (13 commits and 55 changed paths from 0.81.0 to 0.81.8). This is a targeted cross-subsystem audit of changed code, release notes, runtime interfaces, and the Windows validation workflow, not compiler verification or proof of parity with any shipped game. No Cargo build, check, tests, WGSL validator, CI dispatch, or executable was run for this milestone.

| Milestone | Integration surface reviewed | Pending runtime validation |
| --- | --- | --- |
| 0.81.1 | NPC model/clip startup budgets, legacy fallback, OMF sharing | Load time, peak memory, rejected models |
| 0.81.2 | Bone mapping, locomotion fallback, palette upload, pose sampling | Original mounted clip availability, T-pose and CPU/GPU deformation |
| 0.81.3 | DDS sized requests, cache keys, normal/gloss conversion, texture size arithmetic | Cold/warm cache, material fidelity, RSS |
| 0.81.4 | Portal/HOM conservative visibility, LOD ranges and shadow budgets, distant poses | Missing geometry, shadow/LOD changes, CPU/GPU time |
| 0.81.5 | Water snapshot/fallback, fog, foliage alpha and mip budgets, shader interfaces | Naga validation, GPU feature combinations, water/interior/vegetation |
| 0.81.6 | Inventory ownership/profile, HUD, trade and radiation save field | Input, item use, trade, legacy format-2 saves |
| 0.81.7 | Navigation, animation crossfade, NPC/door occlusion, dialogue gating | Collision sweeps, blocked paths, animation handoffs |
| 0.81.8 | Task authority, trigger limits, patrol restore, interaction reachability | Lua compatibility, event ordering, saved NPC and quest states |

## Corrections made

- An incidental patrol could be discarded on loading an anchor between authored waypoints. Keep the startup patrol selection independent of the mutable target; rebase to the nearest valid authored waypoint and use the restored motion goal when it belongs to that patrol. Explicit jobs/terrain and non-random character rules retain precedence. Reject zero-length or sub-millimeter saved edges, which the motion snapshot already excludes. No new save fields.
- Authored campaign, task and dialogue actions now share the native task authority check. Unknown task IDs and direct terminal writes to native-managed tasks fail rather than bypass condition/reward evaluation. Existing staged story transactions remain in place.
- Validate and prune malformed dialogue graphs and stale bindings when installing a campaign; retain valid authored order. Keep selection-time dynamic gates and execution-time validation. This avoids repeatedly walking a whole authored dialogue graph just to draw the interaction prompt.
- Full-size RAM DDS entries can serve smaller nearest-sampled variants directly without cloning their entire original pixel payload first. Reject dimension-product overflow. Preserve the cache version, keys and texel algorithm.
- Reuse immutable sRGB lookup tables across mip chains; use wide coordinate arithmetic for large dimensions rather than overflowing u32 during mip generation. Preserve previous filtering, cutout coverage and extra-mip caps.
- Allocate the NPC skinning command encoder lazily, only on visiting a mesh with a compatible palette/part. Existing finite-input and CPU fallback checks remain; no shader or bind-group layout change.
- Six regression fixtures and the existing synthetic integration gate extended to check one-shot Lua and authored task authority before the normal single-reward path. They are written but unexecuted.

## Save compatibility

Native JSON FORMAT remains 2 and the radiation default remains zero for older saves. Existing roster, logic, animation, inventory, door and motion validation still applies. Older saves missing optional state fields use the existing defaults. Restores require the same compatible level/NPC/door/catalog data; unsupported, changed or malformed saves may be rejected. This is not compatibility with proprietary binary game saves. The incidental patrol recovery is deterministic for an unchanged imported patrol list, but is still an approximation of intent when multiple patrols overlap. Full NPC runtime/VM serialization is not implemented.

## 0.82.0 validation order (not executed)

1. Use the existing manually dispatched Windows x64 validation workflow on the 0.82.0 commit, verify the exact SHA/version, toolchain and dependency resolution. The old path-specific automatic trigger is not changed in this source-only release. Record Cargo.lock and metadata.
2. Run workspace/all-targets/all-features check, base and all-feature tests, including Naga WGSL parsing/validation. Investigate failures before proceeding; the pinned dependencies, native decoder, Lua, audio backend and GPU APIs require actual compilation.
3. Build release Windows x64 with all features. Run CLI version, check-demo and check-runtime smoke gates. Review the diagnostic artifact and release ZIP; no retail assets should be packaged.
4. On a machine with a supported GPU and lawfully mounted installation, test menu-to-session startup, several locations, navigation and collision, NPC transitions, quest callbacks, inventory/trade and save/load. Test a new and older native save, mid-route NPC and animation state, and a corrupt slot. Verify that rejected loads do not damage the active session.
5. Compare identical cold/warm loading and 60-second baseline/fast rendering runs. Collect CPU time, GPU scene time (excluding separate compute), frame times, working set/private bytes, cache hits, clipping/shadow quality and fallback reports. GPU memory must be measured separately; logical cache and upload caps are not VRAM measurements.
6. Record the result per subsystem, repair issues, and label any resulting ZIP experimental until interactive validation succeeds.

Known limits: no actual build status, FPS/RAM/VRAM improvement or complete game compatibility has been established by this audit. The renderer still uses approximate water/lighting, a single interaction occlusion ray can reject some holders, selected Lua APIs are incomplete, and A-Life remains bounded and level-local.

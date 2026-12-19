# 0.86.0 — Next-Generation Native Rust Renderer

## Scope and provenance

This milestone extends the existing independent Rust/wgpu renderer. The reference audit examined the general organization of OpenXRay 1.6's resource manager, scene submission graph and renderer phases at [development revision e973013](https://github.com/OpenXRay/xray-16/tree/e973013044fd9afcfa4eb214a811988d14b71a0d/src/Layers). No upstream implementation, shaders, game textures or game levels are imported by this change. Existing Rust resource loaders, WGPU/WGSL, camera, physics, UI and gameplay subsystems are retained.

| Reference concern | Independent implementation |
| --- | --- |
| Resource ownership and reset lifecycle | `framegraph::TargetPlan` and `State::resize` |
| Ordered scene phases and composition | `framegraph::Schedule`, world stage dispatch in `gpu.rs` |
| Scene submission and alpha ordering | reusable `gpu::draw_list::DrawList` |
| Scene capture and postprocessing separation | `Deferred::snapshot`, `screen_effects`, `Post::encode` |
| Material resource limits | `Scene::validate_texture_limit` and persistent texture streaming scratch |

The schedule describes logical dependencies and checks initialized resources, attachment read/write conflicts and the presentation tail. It is not a general-purpose render-graph allocator or explicit GPU barrier implementation; wgpu manages actual texture usages and synchronization.

## Frame flow

- Acquire the surface before per-frame camera/environment work and streaming. Run existing portal/frustum/HOM culling and prepare one camera draw list.
- Shadow passes (sun, spot and rain), independent of camera culling.
- Deferred mode: geometry into the existing three G-buffer attachments and depth, sky/background, deferred lighting with existing SSAO options, optional immutable half-resolution snapshot, SSR/SSGI.
- Forward composition: opaque geometry when not deferred; transparencies sorted far-to-near, water and rain. Preserve index-range order; merge only immediately adjacent triangle ranges in the same mesh.
- HDR mode: exposure compute, quarter-resolution bloom, optional separable blur through a second quarter-resolution target, tone mapping with optional spatial luma-edge filtering (FXAA-style).
- Capture the scene before UI, draw UI, submit and present. Native save formats and UI preference schema are unchanged.

If the inverse view-projection is non-finite, the frame uses the existing forward path. Existing shaders for environment lighting, shadowing, water, skinning, PBR/IBL and screen-space effects remain in use.

## Target budgeting

Default estimated internal target payload: 128 MiB. `XRAY_FRAME_BUDGET_MIB` is read at session startup and clamped to 64–512 MiB. The estimator includes 4 bytes per depth pixel, 16 per G-buffer pixel, 8 per HDR pixel, 8 per quarter-resolution bloom pixel (another 8 with blur), and 8 per half-resolution snapshot pixel. Half/quarter dimensions round upward, including odd window sizes.

When the requested layout does not fit, drop blur, snapshot-dependent effects, HDR/FXAA, then deferred. Invalid or over-budget forward sizes temporarily suspend drawing. Recheck the original request when dimensions change and rebuild the advanced layout if it fits. Same-layout resize reuses pipelines and rebinds targets. Advanced pipeline validation errors fall back to forward. Resize and pipeline creation can temporarily hold old and new allocations and may stall the event thread. The budget is NOT total VRAM and excludes swapchain, driver overhead, shadow maps, textures/meshes and other GPU resources. OOM/device-loss recovery is not guaranteed.

| Startup flag | Function |
| --- | --- |
| `XRAY_FXAA=1` | Select the optional HDR tone-map spatial edge filter; implies HDR/deferred in a player session |
| `XRAY_BLOOM_BLUR=1` | Add horizontal and vertical bloom blur, implies HDR/deferred |
| `XRAY_FRAME_BUDGET_MIB` | Estimated internal target payload cap (default 128 MiB) |

The two new effects are opt-in environment flags, not new UI toggles. Existing graphics flags keep their existing meanings. The FXAA-style filter operates after tone mapping inside the tone pass, not on temporal history; UI is not filtered. Extra shader samples/passes cost GPU time.

`XRAY_FRAME_PLAN` reports the selected dimensions, bytes, budget and actual target layout at session initialization and resize. `XRAY_DRAW_LIST` reports the last frame's opaque/transparent mesh packets, indexed ranges and merged ranges at the existing performance reporting interval. Existing performance and streaming diagnostics remain. Candidate/victim arrays retain their capacity and distance is calculated once in the streaming scan. All source diffuse/normal/detail/height textures must fit the actual device dimension limit before GPU allocation or coarse staging.

## Validation to run manually later

1. Compile the workspace with GPU features; run Rust regression fixtures and Naga validation of all WGSL entry points. No tests were executed in 0.86.0.
2. Check Forward, Deferred, HDR, SSAO, SSR/SSGI and water independently with legally available test resources. Compare captures with FXAA and blur on/off.
3. Resize to odd dimensions, minimize/restore, enlarge to trigger fallback and shrink to restore; inspect `XRAY_FRAME_PLAN`.
4. Check alpha ordering, shadows, fog, rain, animation, UI and scene capture for regressions.
5. Compare CPU/GPU timing, triangle counts, draw calls, frame-target estimates and actual VRAM on real GPUs. Test low-memory hardware separately.
6. Only after manual verification prepare an experimental Windows x64 artifact.

Remaining work includes complete material and shader-format compatibility, verified image quality, full temporal antialiasing and history, more advanced volumetrics/lighting, robust device recovery, GPU/CPU profiling and end-to-end compatibility. This milestone does not claim exact visual recreation of any proprietary game, successful compilation, stable runtime or performance gains. No automatic builds were triggered by this development work.

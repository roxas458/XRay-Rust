# 0.88.0 — Advanced Shader Runtime & GPU Resource Management

Source-only development milestone. Existing Rust, wgpu and XRF components stay in place. No game assets, C++ engine DLLs, or upstream shader source are imported by this change.

## Architecture audit

OpenXRay reference revision: [e973013044fd9afcfa4eb214a811988d14b71a0d](https://github.com/OpenXRay/xray-16/tree/e973013044fd9afcfa4eb214a811988d14b71a0d). Architectural reference areas: `Layers/xrRender/Blender.h`, `Blender_Recorder.h`, `Shader.h`, `TextureDescrManager.h`, `ResourceManager.h`, `R_Backend.h`, and `r__dsgraph_structure.h`. The independent implementation follows the general separation between material declarations, compiled state, texture descriptors, resource ownership, and ordered draw submission; it does not translate implementation code or reproduce proprietary visual assets.

| Area | Rust implementation | Remaining gap |
|---|---|---|
| Material pass routing | `material_runtime::MaterialPlan` distinguishes shadow depth, G-buffer/opaque and transparent participation. Ordered transparent packets select alpha, additive, multiply or water snapshot variants. | No arbitrary legacy multi-pass/blender or script-driven shader compiler. |
| Compiled state | Scene pipelines are keyed by destination format and typed variant, and reused across target rebuilds. Commit new entries only after the existing wgpu validation scope succeeds. | Device-local only; no persistent driver cache, no hot-reload generation key, no caching all deferred/post/sky pipelines. |
| Texture descriptors | XRF decoding; mip hierarchy and decoded dimensions/payload validation; explicit normal-pass bump/companion fallback if the THM pair cannot be resolved. | No new codecs, no full THM or proprietary shader interpretation; no parallax inference for fallback. |
| Resource ownership | Stable coarse texture and bind group, one active preparation job or pending high-resolution upload, full allocation reservation, invisible-victim eviction. | Applies only to eligible static opaque base-color world textures; not a whole-engine or actual driver memory limit. |
| Draw preparation | Same conservative broad-phase visibility for streaming and draw packet preparation. Optional scoped worker evaluates disjoint ranges using immutable CPU bounds/HOM; deterministic order. | GPU commands remain on the render thread; the optional scoped worker is not a persistent job scheduler. |

## Streaming controls

Existing `XRAY_TEXTURE_STREAM=1` and `XRAY_ARCHIVE_STREAM=1` controls remain. New limits are read at initialization.

| Variable | Default | Range |
|---|---:|---:|
| XRAY_STREAM_STAGING_MIB | 16 | 4–64 |
| XRAY_STREAM_RESIDENT_MIB | 8 | 4–64 |
| XRAY_STREAM_UPLOAD_KIB | 1024 | 256–4096 |
| XRAY_PARALLEL_VISIBILITY | 0 | 0/1 |

Each high-resolution image is also capped at the smaller of 8 MiB and the resident limit. The staging limit counts retained RAM source pixels; one prepared decoded payload is separately bounded by its full image size. Driver allocation alignment, resources outside this subsystem, and queue-internal staging are not measured by these caps. The upload limit counts streamed RGBA bytes queued per frame, not initial scene loads, buffers or other textures. Each upload slice contains complete texel rows. The low-resolution binding remains active until all levels are queued; failed, changed or abandoned jobs keep the low-resolution image. High-resolution binding replaces it on the render thread. Demotion restores the original binding without recreating it.

Parallel visibility is opt-in and starts only with at least 1024 mesh jobs and more than one available CPU thread. Worker failure falls back to serial preparation.

## Diagnostics

- `XRAY_STREAM_LIMITS` — logical budget configuration.
- `XRAY_STREAM_QUEUE` — bytes reserved/prepared, outstanding job, upload slices, abandon/failure counts for the frame.
- `XRAY_STREAM` — existing residency and promotion statistics.
- `XRAY_PIPELINE_CACHE` — retained scene pipeline entries and cumulative cache hits/misses.
- `XRAY_VISIBILITY_PREP` — mesh job count and whether a worker was used.
- `XRAY_BUMP_BINDINGS` — resolved bump pairs and explicit sampler fallback count.

## Deferred manual validation

1. Manually compile Windows x64 with the existing validation workflow; run the accumulated Rust regressions and wgpu shader validation.
2. Compare Forward and Deferred/HDR, including transparent ordering, cutouts, additive/multiply and water fallback; resize repeatedly and check cache counters and error fallback.
3. Enable RAM streaming or archive streaming independently; use a small upload cap and verify that texture bindings switch only after all mip rows are uploaded. Move rapidly, test budget pressure and missing/changed archive resources.
4. Compare serial/parallel visibility, static/dynamic geometry, portal/HOM results and draw counts using the same camera. Measure CPU time rather than assuming a speedup.
5. Check malformed DDS headers, odd extents, and absent or aliased bump inputs. Inspect visually using authorized test assets.

No compilation, unit-test execution, WGSL validation, GPU/campaign benchmark or automatic workflow dispatch was performed for this source update. Performance gains and compatibility are not established.

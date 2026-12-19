# 0.87.0 — Advanced Materials, Lighting & Atmospheric Rendering

## Architecture audit and provenance

The independent renderer retains the 0.86.0 frame schedule, XRF resource decoding, wgpu and WGSL. The architecture reference is OpenXRay's development revision [e973013044fd9afcfa4eb214a811988d14b71a0d](https://github.com/OpenXRay/xray-16/tree/e973013044fd9afcfa4eb214a811988d14b71a0d/src/Layers/xrRender). Reviewed `Blender.h`, `Blender_Recorder.h`, `Shader.h`, `TextureDescrManager.h`, `ResourceManager.h`, `R_Backend.h`, `r__dsgraph_structure.h` and `Light_Package.h`. The reference distinguishes material descriptions, texture/sampler inputs, compiled pass state, draw submission and light categories. No upstream implementation, game shader, texture or level is imported. This update changes generic mechanisms rather than recreating protected game-specific visuals.

| Reference concern | Independent source path | Remaining limit |
| --- | --- | --- |
| Material description and pass state | XRF Surface resolver, DrawMode/BlendClass, TransparentPipelines | Arbitrary authored blend factors, sampler states, multi-pass shader scripts unsupported |
| Texture metadata | Existing XRF THM/base/detail/bump inputs | Not a general original shader compiler |
| Ordered draw graph | DrawList transparent packets with per-class pipeline dispatch | Mesh-center sorting, not per-triangle sorting |
| Light categories | LocalLight records, bounded LightSelection and shadow pass | Eight active lights, two spotlight maps, no clustered light grid |
| Resource ownership | ShadowQuality, grass cache, existing TargetPlan | Payload estimates, not actual driver memory |

## Material routing

Previous import treated added and multiplied surfaces as ordinary alpha blends. Distinguish the descriptor families at import, carry them through batching, and apply separate conventional equations in LDR/HDR. Existing opaque, alpha-test, alpha blend and water modes remain supported.

- Alpha: existing straight-alpha blend.
- Additive: destination + source RGB times source alpha, cutoff retained; preserve destination alpha.
- Multiply: destination times a factor which interpolates from white to texture RGB by alpha coverage; preserve destination alpha.
- The additive and multiply shader branch treats the texture as a contribution, not a fully illuminated surface. Fog attenuates the contribution; fully fogged pixels are neutral. Actual XRF classifications can contain additional authored blend behavior, so the existing approximation audit flag remains set. No claim of exact original shader behavior.
- All transparent families stay in one back-to-front camera list. Select the water snapshot pipeline only for water; do not reorder by pipeline, and do not write depth on transparent draws.

## Light, shadows, fog and sky

The active light ranking retains the previous eligible scene light IDs with a 10% rank-only preference. Actual color/attenuation and the distance eligibility cutoff are unmodified. Legacy and PBR local shading share one cone/falloff function and avoid redundant legacy local shadow work when PBR is selected.

Shadow resolution is derived from requested size, GPU texture limit and estimated sun/spot/rain depth payload. Existing directional coverage and triangle limits remain. Snap the light-space center using the selected resolution; scale receiver bias with map resolution and optionally use four comparison taps per sun-cascade sample. The existing caster candidate vector now retains capacity.

Height-fog extinction integrates a bounded exponential profile analytically using a series near the horizontal limit. Directional in-scattering uses four or optionally eight shadowed midpoint samples, with a bounded broad/aerosol phase. Sky horizon haze uses the same mounted weather fog color and density when atmosphere is enabled. This is a camera-relative volume approximation, not voxel froxels, authored local fog volumes or a verified physical model.

| Startup variable | Default / range | Purpose |
| --- | --- | --- |
| `XRAY_SHADOW_SIZE` | 1024 / request 256–2048 | Directional map size, rounded down to a supported power of two |
| `XRAY_SHADOW_BUDGET_MIB` | 32 / clamped 8–64 | Estimated depth-attachment payload for sun, spot and rain; lower sun resolution if needed |
| `XRAY_SHADOW_PCF` | 0 | Enable the four-tap sun-cascade filtering |
| `XRAY_VOLUME_HIGH` | 0 | Use eight instead of four volume-shadow samples if `XRAY_ATMOSPHERE=1` |

These startup controls are environment flags, not new UI settings. `XRAY_SHADOW_PLAN` reports actual map sizes and estimated payload. The screen-target limit from 0.86.0 is separate. Neither budget includes driver overhead or all scene resources. Quality flags can increase GPU cost.

## Water, reflections and indirect lighting

The viewport dimensions are uploaded with the camera matrix. Half-resolution water lookups map projected coordinates to 2x2 source blocks, including odd window dimensions. Refraction offsets and confidence use the actual full viewport. Keep depth checks and environment fallback.

Opaque SSR refines the existing screen-space crossing three times and compares the refined full-resolution hit depth to the immutable snapshot's depth before blending. Rough-surface reflectivity is tapered, and the eligible wetness/emission gate agrees with main shading. SSGI rejects mismatched snapshot source depths, reduces diffuse gather for metallic/self-lit receivers and attenuates indirect bounce by distance fog. The existing bounded screen-space techniques remain limited to visible surfaces; no temporal history or ray tracing is introduced.

Fixed-size ambient-volume selection avoids allocating/sorting every candidate per frame. The BRDF integration table is cached in CPU memory and still uploaded to each GPU device.

## Vegetation and memory

Grass-stream cache keys include material name, draw mode, dimensions and a session-local non-cryptographic pixel fingerprint to prevent stale same-name texture reuse. Before replacing a region, estimate the vertex/index payload (32 MiB cap) and the old-plus-new unique base images (24 MiB cap); existing 4 MiB mip cap remains. On limit rejection keep the previous region and retry later. The caps exclude transient CPU builder output, old geometry retained by in-flight commands, driver overhead and other scene allocations. Hashing adds CPU work, and the resulting performance tradeoff is not measured. The grass diagnostic now includes estimated base and geometry bytes.

## Manual validation plan

1. Compile default and native-xrf/viewer configurations; run existing Naga WGSL tests and new Rust contract fixtures (blending, height integral, depth agreement, odd snapshot coordinates, selection, shadow budget/snapping and cache identity).
2. Exercise mixed translucent materials and water in Forward and Deferred/HDR, with and without snapshot. Inspect depth ordering, cutouts, alpha and fog.
3. Test moving cameras around local lights and overlapping environment volumes. Compare shadow presets, low-budget fallback, cascade seams and sub-texel stability.
4. Compare fog with atmosphere off/on, low/high volume quality, sky at day/night, wetness under occluders, SSR/SSGI near silhouettes and water at odd dimensions.
5. Check vegetation region changes, cache rejection, CPU/GPU timings, peak memory and render-target diagnostics.
6. Only after manual verification prepare an experimental Windows x64 package.

All changes are source-level. No build, tests, WGSL compiler or real GPU validation was performed for 0.87.0. No automatic builds are requested. Exact material/shader compatibility, final visual appearance, stability, RAM/VRAM usage and performance improvements remain unverified.

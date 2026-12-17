# XRay-Rust 0.48.0 — materials and physically based lighting

## Reference review
OpenXRay dev: [legacy bumped surface loading](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/sload.h), [rain normal patch](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/rain_patch_normal_new.ps), and [R3 rain depth pass](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender_R2/r3_rendertarget_draw_rain.cpp). Independent Rust/WGSL implementation. Existing pinned XRF libraries and bump pair decoder remain unchanged. No new IX-Ray/Anomaly comparison in this release.

## Experimental options
- XRAY_PBR=1: GGX distribution, Schlick-GGX Smith masking, Schlick Fresnel, diffuse energy partition and direct sun/local lighting. Roughness is derived from legacy gloss and a material baseline. Metallic is a conservative texture-name token heuristic, not authored PBR data. Environment lighting uses existing weather cubemaps with roughness-dependent ambient approximation, not prefiltered IBL or a BRDF LUT.
- XRAY_WATER_SSR=1: bounded 20-step ray march using the immutable half-resolution opaque HDR/linear-depth snapshot. Falls back to cubemap reflection on misses. Requests deferred HDR. Can be used independently of water refraction and opaque SSR.
- XRAY_PUDDLES=1: procedural patches on nearby flat eligible surfaces as wetness rises; modifies roughness and reflection. No fluid simulation or terrain-height basins.
- XRAY_RAIN_OCCLUSION=1: top-down 512-square Depth32Float map, 70 world-unit half extent, 160,000-triangle budget, sampled by wet shading and opaque SSR. No per-surface historical wetness; outside map defaults to exposed; transparent roofs are not supported.
- XRAY_WET_SURFACES=1: retains smoothed rain wetness. Puddles also enable wetness.
- Legacy blend alpha is retained; opt-in PBR uses a bounded Fresnel alpha adjustment. No new order-independent transparency or faithful additive/multiplicative blending.

## Memory
No larger G-buffer or extra water SSR snapshot. Two existing G-buffer property channels carry metallic/roughness. Material uniform increases from 32 to 48 bytes per mesh; atmosphere from 112 to 128 bytes. Rain depth map adds 1 MiB when enabled, separate from 96 MiB G-buffer/post/snapshot budget. Disabled rain depth uses one texel. GPU runtime performance is unmeasured.

## Validation
Manual Windows x64 workflow remains dispatch-only. New CPU regression tests cover material defaults, normalized properties, puddle exclusion and rain projection. Existing Naga tests cover modified WGSL. Check forward and deferred materials, bump/gloss fidelity, water SSR and refraction independently, sheltered vs open surfaces, transparent materials and resize/fallback. No build, shader validation or in-game GPU run performed.

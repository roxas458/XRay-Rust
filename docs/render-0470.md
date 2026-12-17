# XRay-Rust 0.47.0: experimental reflections and water

## Architecture reference

Reviewed OpenXRay dev files: [water shader](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/water.ps), [water material setup](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/effects_water.s), [rain gloss](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/rain_apply_gloss.ps) and [R3 rain pass](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender_R2/r3_rendertarget_draw_rain.cpp). Independent Rust/WGSL implementation; no upstream shader code copied. XRF dependency pins unchanged. No new comparative IX-Ray or Anomaly source review in this release.

## Runtime
- Authored sky cubemaps already loaded through the existing weather/asset path are sampled in forward and deferred material shading, blended between adjacent keyframes and tinted by authored sky color. Analytic environment fallback remains when sky assets are missing.
- Animated water uses two procedural wave components plus scrolling authored normal data when a material supplies a normal map. Fresnel environment reflection and color absorption are approximations, not original water shader parity.
- XRAY_WET_SURFACES=1: smoothed wetness rises with rain and decays after rain, affecting mainly horizontal nearby surfaces through diffuse darkening and gloss. No rain occlusion, puddles or material-specific drying yet.
- XRAY_SSR=1: at most 24 ray steps per eligible opaque pixel, reconstructs position from depth, detects a depth crossing, fades at screen edges and distance, and samples the opaque scene snapshot. Off-screen objects, transparent meshes and water do not participate in SSR. No temporal history or hierarchical depth.
- XRAY_WATER_REFRACTION=1: samples distorted opaque scene color with a linear-depth guard, avoiding many foreground samples. Not physical transmission, shoreline foam or full water depth simulation.

Both screen-space flags request deferred HDR and share a single half-resolution RGBA16Float target. Snapshot alpha stores nearest linear opaque depth (sky uses a large sentinel); RGB stores 2x2 averaged HDR. Source and destination are separate, and SSR is composited before transparent meshes. Tone mapping follows rain and transparency, with UI afterwards.

Snapshot bytes = ceil(width/2) * ceil(height/2) * 8. At 1080p: 4,147,200 bytes; at 1440p: 7,372,800 bytes. G-buffer + post + snapshot limited to 96 MiB; shadow, depth, assets and driver allocations excluded. If budget exceeded, effects are disabled (resize fallback persists for the current session). Forward is still the default.

## Manual validation

Run Windows x64 validation manually. Check new WGSL modules and pipeline layout validation, original sky textures, glossy surfaces, rain accumulation and drying, SSR at screen edges and depth discontinuities, refraction around foreground objects, odd resolution, resize, and HDR fallback. Compilation, shader validation and in-game GPU tests have not been performed.

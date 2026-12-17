# 0.56.5 — Retail Shader Reconstruction & Advanced Surface Rendering

Source revision. No automatic build or Rust/WGSL compilation, tests or retail validation. Last verified retail build is 0.56.0. See [0.56.4](retail-0564.md).

- Terrain: resolve layer THM-declared bump/correction pairs via the existing mounted resolver. Blend original layer normals/gloss with the original RGBA mask in both forward and deferred rendering. Missing layers use a neutral tangent normal; no generated detail from diffuse color. Separate periodic linear atlas, no cross-tile mips. Allocate up to 8 MiB from remaining scene headroom after reserving the existing 24 MiB potential mip allowance. Log XRAY_TERRAIN_BUMP. Current world-aligned tangent frame and blend are approximations, not exact original shader reconstruction.
- Optional parallax: two height reads with a bounded refined displacement, existing cutoff and distance retained.
- Material names: distinguish explicit glass-like names from arbitrary transparent materials. Apply bounded Fresnel/environment response while retaining authored texture alpha. Not a complete retail glass shader classification; name heuristics remain. Existing metallic PBR approximation retained, no authored metal/roughness reconstruction.
- Water: permit authored water bump pairs in the existing normal-map budget, two scrolling normal samples if available, reject foreground refraction leakage and retry undistorted point. Existing screen-space reflection path retained.
- Environment: skip duplicate cubemap sample if both keyframes resolve to the same texture. Existing indoor probes, shadowed scattering and Vulkan pipelines retained. No full indoor/light-shaft or Vulkan pipeline reconstruction claimed.
- Two new regression checks for atlas gutters and glass classification, not run.
- Existing texture size limits, resolution, shadows and LOD defaults unchanged. Actual FPS, fidelity and asset coverage unknown. Manual workflow only; expected artifact XRay-Rust-0.56.5-Windows-x64-experimental. Verify all accumulated revisions in a fresh retail session.

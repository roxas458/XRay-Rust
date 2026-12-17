# XRay-Rust 0.49.0 — indirect and environment lighting

## Reference review
OpenXRay dev: [combine_1.ps](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/combine_1.ps), [ssao_calc.ps](https://github.com/OpenXRay/xray-16/blob/dev/res/gamedata/shaders/gl/ssao_calc.ps), [R_Backend_hemi.cpp](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/R_Backend_hemi.cpp). Independent Rust/WGSL implementation. Existing pinned XRF libraries unchanged; no new IX-Ray or Anomaly review.

## Opt-in paths
- XRAY_SSGI=1: requests deferred HDR and shared half-resolution snapshot. Twelve deterministic neighboring screen samples gather lit color, weighted by receiver and source normals, distance, midpoint depth rejection and receiving albedo/hemisphere. Bounded additive contribution before SSR; no temporal history, multi-bounce transport, offscreen radiance or full visibility tracing.
- XRAY_IBL=1 (with XRAY_PBR=1): existing sky DDS cube faces get a linear-light box-filtered mip chain. Roughness selects LOD; generated 32x32 RGBA8 BRDF integration LUT uses 64 GGX samples per texel. Face-local mip filtering is not a seam-aware GGX convolution. Diffuse environment approximation is not a true irradiance convolution.
- XRAY_LIGHT_PROBES=1: up to eight nearby authored ambient environment modifiers (flag 8) act as spherical ambient volumes. Surface position determines blend. No baked SH coefficients or captured local cubemaps. Global weather ambient remains fallback.
- XRAY_SSAO_HIGH=1: 16 rotated depth samples rather than 8; requests deferred mode. No temporal denoising.
- Original lightmap alpha hemisphere data is already sampled at vertices through XRF and remains available to indirect shading and SSGI. No new RGB lightmap decoder or per-pixel lightmap sampling.

## Memory and performance
No extra screen-sized target if the reflection snapshot already exists. With SSGI alone, the shared snapshot requires 3.96 MiB at 1080p or 7.03 MiB at 1440p. Existing 96 MiB G-buffer/post/snapshot budget remains. LUT 4 KiB, ambient probes 256 B, atmosphere uniform +16 B. Optional full sky mip chain adds approximately one third of base cubemap texture bytes (about 3 MiB for 24 128x128 six-face RGBA cubes). No measured performance data.

## Validation
Manual Windows x64 workflow remains dispatch-only. Three new CPU tests for LUT and probes, SSGI WGSL added to existing Naga validation. No build, shader validation or interactive GPU run performed. Check all flags independently and combined, indoor/outdoor transitions, cubemap seams, SSGI light leakage, resize and fallback.

Next milestone: original Call of Pripyat main menu and interface reconstruction.

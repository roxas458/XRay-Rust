# 0.56.6 — Original R2/R3/R4 Rendering Architecture & Shader Compatibility

## Architecture audit

Reference only, no C++ or HLSL source imported. [OpenXRay renderer modes](https://github.com/OpenXRay/xray-16/wiki/%5BEN%5D-Engine%27s-command-line-keys): R2 corresponds to full dynamic DX9 lighting; R3 to enhanced dynamic DX10; R4 to enhanced dynamic DX11. The [R4 combine implementation](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRenderPC_R4/r4_rendertarget_phase_combine.cpp) separates deferred composition, volumetric light combination, bloom and final processing.

| Stage | Current independent Rust implementation | Remaining parity gap |
|---|---|---|
| R2/R3/R4 material selection | XRF surface metadata, local THM/bump/lightmaps, WGSL | Original per-family shader programs and pass state |
| Geometry | G-buffer, authored geometry, cutout/foliage flags | Original packed material/lighting semantics and MSAA |
| Lighting | Deferred full-screen resolve, sun and local lights | Exact original light accumulation/material LUT |
| Volumes | Optional bounded shadowed fog and sun shafts | Dedicated volumetric accumulation and original quality modes |
| Composition | HDR, exposure, bloom; forward transparency | Original tone mapping, distortion, additive/multiply blend states |
| Reflections | Original sky textures, optional SSR and refraction | Original water/environment algorithms |

R2/R3/R4 are architectural reference targets, **not** three implemented selectable native renderers. The Vulkan/wgpu path remains the independent renderer.

## Source changes
- Import WeatherDescriptor.sun_shafts_intensity through the original mounted weather cycle. Finite values are bounded to 0..4 and interpolated across midnight. Optional XRAY_SUN_SHAFTS=1 adds an eight-point near-volume integral along the view ray, limited to 48 m, weighted by sun direction and active shadow coverage. No extra target allocation. This is an experimental shadowed scattering approximation; it does not yet produce the original sky-only or dedicated volumetric passes.
- Optional XRAY_RETAIL_LIGHTING=1 modulates ambient by the existing authored baked occlusion, retains independent direct/local lighting and separates metal diffuse/specular with tinted Fresnel and roughness-dependent environment sampling. Existing PBR path is preserved; no exact retail material lookup table or new authored maps claimed. With XRAY_LIGHT_PROBES=1 use existing spatial ambient volumes; XRAY_IBL=1 enables the existing sky mip chain.
- Retain original level shader identifiers; log XRAY_SHADER_AUDIT and XRAY_SHADER_FAMILY (up to 128 distinct names). Report additive/multiply modes still approximated by alpha blending. Use shader name as well as texture name for conservative glass/metal hints. Do not execute legacy shader bytecode or silently call these materials fully supported.
- Regression test: authored shaft intensity interpolation, midnight wrap, invalid nonfinite input. Not executed.
- Default render resolution, texture sizes, LOD and shadow settings unchanged. New lighting paths are opt-in to isolate their effects. No measured improvement asserted.

## Manual validation gate
Last verified retail run: 0.56.0. The accumulated 0.56.1–0.56.6 source changes have not been compiled or run. Keep the 0.56.0 archive as fallback. Trigger only [Windows x64 validation](https://github.com/roxas458/XRay-Rust/actions/workflows/windows-validation.yml) on main manually. Expected artifact: XRay-Rust-0.56.6-Windows-x64-experimental. Workflow performs native checks, tests (including shader validation), and release build. Do not advance to more large rendering changes until this revision compiles and actual retail output is compared.

Fresh session: run play-session with the mounted CoP 1.6.02 path, level zaton, quality low, weather default_clear, hour 12, and a new save. Reproduce the previous 1920x1027 Deferred + HDR test with matching settings; choose identical locations and time of day in original and Rust engine. First baseline with new flags unset; then use XRAY_RETAIL_LIGHTING=1 and XRAY_SUN_SHAFTS=1 individually (weather must have nonzero authored shaft intensity). For reflection comparison, existing XRAY_IBL=1 is a separate optional feature. Collect screenshot pairs (terrain near/far, foliage, indoor/outdoor contrast, metal, glass, water, shadows), XRAY_SHADER_AUDIT, XRAY_TERRAIN_BUMP, XRAY_PERF and XRAY_GPU_TIME. Existing optional feature flags must match between runs. Check menus and NPC dialogues as well. No automatic dispatch; no Rust/WGSL compilation, tests or GPU validation performed at publication.

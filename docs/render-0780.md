# 0.78.0 — Native Rendering Architecture & Original Graphics Restoration

Reference only: OpenXRay pinned e973013044fd9afcfa4eb214a811988d14b71a0d, src/Layers/xrRender/r__sector_traversal.cpp, r__sector_detect.cpp, r__dsgraph_build.cpp. Independent Rust/wgpu implementation.

## Implemented
- Portal projection cached only on visit; coalesce pending sector work without losing expanded apertures. Entirely behind-eye portals may be rejected; near/crossing/uncertain projections retain full aperture. Missing/invalid topology or camera sector still yields unrestricted fallback. Portal culling remains explicitly opt-in (XRAY_PORTAL_CULL=1), pending real-game comparison. XRAY_PORTAL_DIAGNOSTICS=1 computes without hiding geometry.
- Authored LOD full-detail gaps use their own indexed geometry bounds rather than whole material batch bounds. No triangle changes, no change to LOD thresholds. Shared/unknown sector memberships remain conservative. Skip HOM tests for batches already rejected by enabled portal culling; do not filter shadow casters by camera sectors.
- Existing texture streaming sees the current portal mask before promotions and archive responses. Existing staging/residency/upload caps unchanged. Stream still opt-in unless archive streaming is attached; no promise of lower VRAM for default settings.
- Optional XRAY_CUTOUT_MIPS=1 generates alpha-weighted RGB mips with approximate base threshold coverage for cutout world materials under the existing diffuse mip budget. Material cache identity includes cutoff. Mips are shared by scene and shadow sampling. Exact alpha coverage is impossible for some small/quantized levels; bounded gain chooses closest available result. Dynamic grass-stream textures are not changed. Default remains prior cutout behavior.
- Normalize validated local light cone directions and color before uniform packing. No change to global lighting equations or atmosphere.
- Six new regression fixtures: lazy projection, behind-eye portal, LOD gaps, two cutout mip tests, normalized spot. Not executed.

## Validation
Manual Windows workflow, workspace tests, fresh Zaton session. Baseline default first; then test XRAY_PORTAL_DIAGNOSTICS=1, XRAY_PORTAL_CULL=1 separately, XRAY_TEXTURE_STREAM=1 and XRAY_CUTOUT_MIPS=1 separately. Compare the same camera routes, FPS, XRAY_PERF / XRAY_PORTAL_RUNTIME / XRAY_HOM_RUNTIME / XRAY_STREAM / XRAY_GPU_MIPS, shadow stability and foliage visibility. Remove opt-in env vars to return to baseline. No measured improvement claimed.

Remaining: original renderer material/shader parity, validated camera sector selection, per-visual sector culling inside shared material batches, full lighting and shadow fidelity, atmospheric effects, dynamic grass and GPU memory budget, real performance comparison. Previous verified compilation is 0.70.1; 0.71–0.78 need compilation. No automatic dispatch.

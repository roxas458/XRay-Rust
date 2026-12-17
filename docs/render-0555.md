# 0.55.5 — World Rendering Performance & Spatial Culling

Source-level experimental update. Windows compilation and interactive retail tests are pending; no FPS gain is claimed.

- Large static opaque/cutout material batches are partitioned by 64 m centroid cells at GPU upload, including streamed grass. One vertex buffer, index buffer and material are retained; each triangle retains its original winding and indices.
- A conservative sphere encloses every referenced vertex, with existing 0.6 m padding. Crossing triangles are not clipped at cell boundaries. At most 128 ranges per mesh; small, single-cell or excessive-cell batches retain the previous path.
- Camera forward and deferred geometry, sun/spot/rain depth passes use the range iterator. Adjacent visible ranges merge and fully visible meshes remain one draw. Shadow budgets still apply to submitted index ranges.
- Grass rebuilds reuse precomputed per-model bend-height bounds rather than scanning model vertices twice per plant. The generated grass geometry and wind weights remain unchanged.
- Animated and inventory meshes retain full index ranges; transparent meshes keep their original ordering. No object indices, collision geometry, A-Life behavior or gameplay logic are changed.
- XRAY_SPATIAL_CULL=0 disables partitioning for an A/B comparison after restarting. XRAY_SPATIAL logs partition counts; XRAY_CULL logs main geometry draw calls, excluded triangles and last CPU draw/present duration. The latter is not GPU timing. Existing XRAY_PERF reports FPS over a five-second window; submitted_meshes is a legacy draw-call label.
- Seven new unit tests cover triangle conservation, visibility, dynamic fallback, merging, crossing geometry and partition limits. Compilation and test execution not performed here.

Architecture references (independent implementation; no upstream code copied):
- [OpenXRay spatial query](https://github.com/OpenXRay/xray-16/blob/e973013044fd9afcfa4eb214a811988d14b71a0d/src/xrCDB/ISpatial_q_frustum.cpp), [LOD rendering](https://github.com/OpenXRay/xray-16/blob/e973013044fd9afcfa4eb214a811988d14b71a0d/src/Layers/xrRender/r__dsgraph_render_lods.cpp), [detail cache](https://github.com/OpenXRay/xray-16/blob/e973013044fd9afcfa4eb214a811988d14b71a0d/src/Layers/xrRender/DetailManager_CACHE.cpp).
- [IX-Ray scene graph](https://github.com/ixray-team/ixray-1.6-stcop/blob/508ac4283bb604ac7d8f14c5eb6a8e7cec6106de/src/Layers/xrRender/r__dsgraph_build.cpp).
- [Anomaly scene graph](https://github.com/fincedev/xray-anomaly/blob/main/src/Layers/xrRender/r__dsgraph_build.cpp).
- See THIRD_PARTY_NOTICES.md for licensing and XRF Tools dependency provenance.

Remaining: original sector/portal traversal, authored mesh/impostor LODs, animation upload scheduling, texture streaming and Vulkan GPU timing. No geometry simplification or texture quality reduction is introduced by this patch. Draw calls can increase when ranges are disjoint; profiling is required.

## Manual validation

Run the existing workflow_dispatch Windows x64 workflow manually. Compare the same retail Zaton save, camera route, quality, resolution, VSync and renderer with XRAY_SPATIAL_CULL=0 and XRAY_SPATIAL_CULL=1, restarting between runs. Capture XRAY_PERF and XRAY_CULL logs and inspect grass, shadows, NPCs and transparent surfaces at cell boundaries.

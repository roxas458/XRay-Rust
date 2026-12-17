# 0.55.9 — Advanced CPU/GPU Optimization & Pre-Build Audit

Source-level changes, not compiled or retail-tested. Windows workflow remains dispatch-only.

- XRAY_GPU_TIMING=1 requests TIMESTAMP_QUERY if supported; otherwise preserves the standard device path. Samples scene encoder GPU time once every 30 frames with nonblocking map/poll and one in-flight readback. Includes shadow, scene and post-processing GPU commands; excludes separate skinning submissions, UI commands, upload scheduling and presentation. XRAY_GPU_TIME reports cumulative sample count, last and mean milliseconds (not full frame GPU time).
- Reuse GPU skinning matrix scratch allocation; reject zero-joint allocations. No changes to skeletal transforms.
- Borrow source texture during downscaling rather than clone its full RGBA allocation. Cache environment flag once per world import; explicitly type the shared geometry cache.
- Generate Cargo.lock explicitly when missing, copy it before the locked check/test/build steps; all metadata/tree steps now locked as well. Repository does not contain a lockfile; first dependency resolution is not reproducible across runs until a resolved lock is committed.
- Experimental HOM adds a 32x32 conservative fine depth grid and 8x8 max-depth hierarchy. Multiple individually covered cells can exclude an object, but partial cells or gaps never count as coverage. Retains the previous single-triangle fallback. Select the 64 largest candidates without sorting all candidates.
- Angular hysteresis retains the current authored MT_LOD facet when scores nearly tie; no true two-facet texture blending yet. Cache observer distance during NPC pose scheduling. Avoid cloning archive paths while the single decoder is busy.
- Five new regression tests cover timestamp conversion, borrowed texture resize, tile depth/coverage and angular hysteresis. No execution claimed.
- Existing experimental portal/HOM/MT_LOD/archive features remain opt-in. No performance gain asserted. Retail dual-facet blending, exact retail HOM rasterization, further pipeline changes and actual build validation remain open.

# 0.55.9 — Advanced CPU/GPU Optimization & Pre-Build Audit

Source-level changes, not compiled or retail-tested. Windows workflow remains dispatch-only.

- XRAY_GPU_TIMING=1 requests TIMESTAMP_QUERY if supported; otherwise preserves the standard device path. Samples scene encoder GPU time once every 30 frames with nonblocking map/poll and one in-flight readback. Includes shadow, scene and post-processing GPU commands; excludes separate skinning submissions, UI commands, upload scheduling and presentation. XRAY_GPU_TIME reports cumulative sample count, last and mean milliseconds (not full frame GPU time).
- Reuse GPU skinning matrix scratch allocation; reject zero-joint allocations. No changes to skeletal transforms.
- Borrow source texture during downscaling rather than clone its full RGBA allocation. Cache environment flag once per world import; explicitly type the shared geometry cache.
- Generate Cargo.lock explicitly when missing, copy it before the locked check/test/build steps; all metadata/tree steps now locked as well. Repository does not contain a lockfile; first dependency resolution is not reproducible across runs until a resolved lock is committed.
- Two new regression tests (timestamp conversion, borrowed texture resize). No execution claimed.
- Existing experimental portal/HOM/MT_LOD/archive features remain opt-in. No performance gain asserted. Retail dual-facet blending, full HOM rasterization, further pipeline changes and actual build validation remain open.

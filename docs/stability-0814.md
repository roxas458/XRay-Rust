# 0.81.4 — Advanced CPU & GPU Performance Optimization

Source-only continuation. Retail 0.81.0 showed roughly 11–24 FPS on GeForce 920MX. No new FPS measurements have been taken.

- Spatial culling retries larger cells (up to 256 world units) rather than immediately discarding the partition of a large material batch. Fast mode starts at 32 instead of 64. Dynamic/transparent meshes still avoid spatial reordering.
- Fast mode may merge visible spatial ranges across small rejected gaps: at most 96 extra indices (32 triangles) and at most one eighth of retained indices per merged range. This trades bounded extra geometry for fewer draws. Authored LOD/impostor gaps are never bridged.
- Portal traversal is available in fast mode. CFORM seeds are accepted only from nearby (6-unit) surfaces; opposing rays that disagree, missing or invalid membership use the unrestricted fallback. This is still a heuristic, not a fully validated original sector classifier.
- HOM discards fully offscreen projected triangles and precomputes edge normals/margins. Conservative full-coverage and depth requirements remain. HOM input remains original explicitly flagged polygons.
- Optional fast mode uses earlier authored LOD selection, 250,000 sun shadow triangles instead of 450,000 in single-map mode (100,000 per cascade instead of 150,000), and authored far indices for eligible shadow geometry without dropping impostor children. Reduced shadow budgets can omit distant casters; no guarantee of identical shadows.
- Stable distant idle NPC full-body loops may update their visual pose at 10/5 Hz; fast mode thresholds are 35/80 units rather than 55/110. Simulation and animation clocks still advance; transitions, partial channels, motion and transform changes remain protected. Visual fidelity can differ at distance.
- GPU timing is requested when supported unless XRAY_GPU_TIMING=0; existing optional feature fallback remains. XRAY_CPU_TIME reports sampled tick, draw/present and visibility CPU duration. Draw/present may include waiting for GPU/presentation, not exclusive CPU execution. GPU scene timestamps exclude separately submitted NPC compute.
- Five regression fixtures cover adaptive partitions, shadow ranges without far geometry, offscreen occluders, ambiguous sector seeds, and bounded range bridging.

## Test profile

PowerShell: set $env:XRAY_FAST_RENDER='1' before the usual launch. Use '0' to restore the baseline. XRAY_PORTAL_CULL and XRAY_HOM_CULL explicitly override the profile. Test-RetailPerformance.ps1 supports -Mode fast; compare against -Mode baseline with the same route, quality and resolution. GPU timing can be disabled with -NoGpuTiming.

## Pending

No build/test run. Consolidated 0.82.0 validation must check missing geometry near portals, shadows, LOD transitions, CPU/GPU timings, draw calls, triangle counts and FPS. No measured improvement or elimination of frame stalls is claimed.

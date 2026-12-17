# 0.55.6 — Native LOD, Sector & Portal Rendering

Experimental source-level implementation, not compiled or retail-tested.

- Read actual progressive SWI windows from pinned XRF LevelGeomSource. Select a validated lower-triangle authored window, with a global 8 MiB auxiliary index budget; no invented mesh simplification. Invalid or absent windows keep full detail.
- Preserve full indices and append alternative indices in the same GPU buffer; material and vertices are shared. Camera passes select one range per visual by conservative radius/distance threshold (minimum 60 m, radius times 50). Non-progressive gaps remain intact. Transparent, terrain, animated and inventory visuals are excluded. Shadow/rain passes retain full-detail ranges while culling individual progressive spans. A 10% two-sided hysteresis prevents repeated switches near the LOD threshold. Material batches containing LOD bypass spatial partitioning to preserve ranges. XRAY_AUTHORED_LOD=0 disables import and GPU LOD for comparison.
- Audit original sector roots, child links and portal endpoints/polygon records at world load. XRAY_SECTORS reports coverage/errors. Camera sector detection and portal-constrained clipping are not active; frustum fallback remains mandatory until verified. MT_LOD impostor records are counted, not rendered.
- Far stationary locomotion NPC poses beyond 110 m may upload at 5 Hz. Named clips, channel transitions, changed position or yaw and fresh visuals retain existing update behavior. Simulation and animation markers are not throttled.
- Grass density uses a continuous radial curve; deterministic placement and nearby detail remain.
- Opaque mip generation accepts a partial contiguous chain under the existing 16 MiB-or-remaining budget rather than rejecting the entire chain. This is bounded loading, not runtime texture eviction. XRAY_CULL now labels the combined excluded triangles from culling and LOD.
- Seven added regression tests cover authored range switching, large-object selection, scene budget/validation, NPC rotation, grass density, LOD hysteresis and partial mip budgets. Tests have not been run.

References: [OpenXRay sector traversal](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/r__sector_traversal.cpp), [FLOD](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/FLOD.cpp), [XRF LevelVisual](https://github.com/xray-forge/xrf-tools/blob/fdf3e918bf42819250881fe12a6335ae63340d9b/crates/xrf-level/src/level/visuals/level_visual.rs). No C++ source copied.

Remaining: camera sector identification, portal clipping, authored impostor rendering, dynamic mip residency/texture streaming, actual Vulkan profiling. LOD adds bounded index memory and may increase draw calls. Windows workflow remains manual-only. Compare the same Zaton route with XRAY_AUTHORED_LOD=0 and 1, restart between runs, record XRAY_PERF, XRAY_CULL, XRAY_SECTORS and XRAY_AUTHORED_LOD; check trees, distant meshes and shadows.

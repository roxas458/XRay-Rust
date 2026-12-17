# 0.55.7 — Native Portal Traversal & Dynamic Resource Streaming

Experimental source-level update. Compilation and retail validation are pending; no FPS gain is claimed.

- Import CFORM face sector ids, preserving alignment when degenerate collision faces are rejected. Camera sector is estimated by a downward, then upward ray against the static collision mesh (50 m limit), with unknown fallback. This does not yet resolve the nearest portal-plane hit or reproduce all retail sector detection.
- Import authored portal polygons and sector-root membership through pinned XRF. Validate references and bound traversal work. Traverse reachable sectors with conservative original-camera frustum sphere tests; near-camera portals remain open. No recursive clipped frusta yet. Unmapped/shared batches remain visible when uncertain. Only whole material batches are filtered, not individual ranges. Dynamic meshes and shadow passes are unaffected.
- XRAY_PORTAL_CULL=1 is opt-in. Default is diagnostic-only, retaining previous rendering. Invalid graph or missing camera sector falls back to normal frustum culling. XRAY_PORTAL_RUNTIME reports sector and reachable count. Validate sector boundaries, underground locations and free camera before enabling permanently.
- Read optional original level.hom through XRF with a 16 MiB input cap and finite triangle audit. No HOM-based geometry suppression yet.
- Grass GPU texture cache releases entries no longer referenced by active streamed meshes. Actual world texture residency remains pending.
- Three new graph/membership tests. Tests not executed here. MT_LOD facet rendering, portal-plane detection, recursive portal clipping, HOM rasterization, world texture streaming and Vulkan GPU timing remain open.

References: [OpenXRay sector detection](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/r__sector_detect.cpp), [portal traversal](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/r__sector_traversal.cpp), [HOM](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/HOM.cpp), [FLOD](https://github.com/OpenXRay/xray-16/blob/dev/src/Layers/xrRender/FLOD.cpp). Independent Rust implementation; no C++ source copied.

Windows x64 workflow remains workflow_dispatch only.

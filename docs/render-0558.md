# 0.55.8 — Native HOM, Impostor Rendering & Advanced Visibility

Source-level experimental implementation. Windows build and retail testing remain pending.
- Portal reachability now propagates conservative projected screen rectangles along consecutive portals, merging alternate paths and revisiting expanded sectors. Invalid starts and work-limit exhaustion fall back to unrestricted frustum visibility. Near-plane/near-camera portals are kept open; both adjacent sectors are seeded near boundaries. XRAY_PORTAL_CULL=1 remains opt-in.
- XRAY_HOM_CULL=1 imports a bounded set of finite authored HOM triangles with flag 1 (double-sided convention; retail verification required). A static mapped opaque batch can be rejected only when a single nearer triangle strictly covers its entire projected padded bounding box. Near-plane crossings, partial cover, missing data and dynamic/transparent batches remain visible. At most 64 largest projected triangles are tested; no hierarchical depth rasterizer, temporal reuse or shadow suppression. Off by default.
- XRAY_HOM_RUNTIME reports candidate count, excluded batches and CPU visibility duration (not GPU time). HOM payload is accounted in scene budget.
- Optional XRAY_ARCHIVE_STREAM=1 creates a bounded background decoder with a separate installation mount. Selected opaque static base textures retain their coarse GPU fallback and metadata rather than full decoded CPU pixels. One request in flight, dimensions and upload/residency budgets verified before promotion; failure retains the fallback. Other texture types retain existing paths. No archive I/O on the draw thread. The initial coarse texture is still generated at load time.
- Six new tests cover alternate portal paths, disjoint apertures, boundary seeding, conservative HOM coverage/depth near-plane fallback, and the archive worker's one-inflight request rule.
- MT_LOD facet rendering, full hierarchical HOM, precise portal-plane sector detection and GPU timestamps are not completed in this commit.
- Manual Windows workflow only; no compile or runtime success asserted.

References: OpenXRay r__sector_traversal.cpp, r__sector_detect.cpp, HOM.cpp, FLOD.cpp; pinned XRF LevelHomFile and LevelPortal. Independent Rust implementation.

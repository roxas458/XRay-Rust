# Render preview — 0.5.0

- Desktop prototype based on wgpu 0.19.4 and winit 0.29.15, pinned deliberately to known APIs, not latest releases. Vulkan, DX12 and Metal are requested; actual backend availability depends on platform and driver.
- Independent scene/mesh/texture contracts validate counts, indices, finite values and approximate CPU input budget. GPU resource handles live with renderer and are dropped on exit; no streaming/eviction yet.
- Preview extracts embedded static and skinned vertex positions, UVs and indices from the pinned XRF OGF reader, including nested children. Uses raw stored coordinates for skinned meshes, no skeleton deformation, LODs, transforms or level-linked geometry.
- DDS base mip via XRF is uploaded as RGBA8 sRGB, with a white texture fallback and diagnostic on failures. Only one simple unlit material per mesh, no original shaders, lighting, transparency or normal maps.
- xrf-level is connected to read level.geom buffer declarations/counts only; does not yet draw the level. 64 MiB input cap may reject large levels. Use trusted local game data.
- 6 new CPU tests; no compiler or graphics device in delivery environment, no test execution or screenshot. No automatic builds.

Validation: cargo +1.100.1 test --workspace --features viewer,native-xrf; run view-demo; test an actual OGF with known texture; verify resizing, backend logs and camera; then validate level buffer ranges. Full transitive dependency/license audit outstanding.

References: https://docs.rs/wgpu/0.19.4/wgpu/ ; https://docs.rs/winit/0.29.15/winit/ ; https://github.com/xray-forge/xrf-tools/tree/fdf3e918bf42819250881fe12a6335ae63340d9b

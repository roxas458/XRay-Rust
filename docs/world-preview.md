# 0.6.0 — world preview

Prior local 0.5.2 testing demonstrated Vulkan first-frame presentation, 1357 OGF paths and one original textured Jupiter model (user screenshot/log). This does not establish world rendering.

This update reads level and level.geom from the mounted installation, resolves shared buffer ranges and first progressive detail windows via XRF, applies tree placement, uses the first texture from the shader table or visual, batches by base texture, downsizes decoded textures to 256 px and draws with a simple face-normal light. Optional level.geomx declarations are inspected; fast-path geometry is not drawn. Every drawable visual is visited, not a sector visibility graph. Missing textures use white; skipped geometry and fallback counts are printed. No lightmaps, original shader semantics, grass, terrain detail system, dynamic props, collision, gameplay, streaming or animated objects. Input limit 256 MiB per file, geometry budget 192 MiB, approximate scene budget 384 MiB and texture budget 96 MiB. CPU decode can transiently allocate more; intended for trusted game data.

The camera begins in an overview based on world bounds. Hold right mouse button for look; WASD, Space/Ctrl and Shift for movement. Existing model commands retain orbit mode.

Six added CPU tests cover level name validation, tree transform, batching, index checks, texture resizing and paths. New code requires compilation via Windows validation workflow and retail testing. Success of a CI build does not prove Zaton renders. No game assets included.

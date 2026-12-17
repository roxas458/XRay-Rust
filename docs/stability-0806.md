# 0.80.6 — Advanced Rendering, Lighting & Graphics Stability

Source-only stabilization; no compilation, Naga test, GPU execution or benchmark was launched.

- Opaque HDR snapshots retain color only from the nearest depth neighborhood, including all-sky blocks. SSR samples the matching 2x2 snapshot texel even on odd-sized render targets.
- Water refraction rejects foreground and sky sentinel depth; distant water SSR fades toward the existing environment reflection.
- Invalid portal apertures request unrestricted traversal fallback. Invalid vertices cannot produce misleading finite mesh bounds; degenerate frustum planes cannot prove containment.
- Rank lights by their actual packed intensity; reject non-finite spotlight inputs before projection. Bound receiver bias and avoid redundant spot comparison at the exact map edge.
- Bound weather blending, fog path length and Fresnel input; skip rain shadow lookup on dry/ineligible surfaces and distant SSR pixels.
- Five new Rust regression fixtures cover invalid portal windows, invalid mesh bounds, degenerate frustum containment, light ranking and non-finite spot projection. Existing Naga validation includes all eleven WGSL shaders.

## Consolidated 0.81.0 validation
Run existing manual Windows workflow, all shader tests, compare odd/even framebuffer dimensions, inspect water silhouettes and sky transitions, portal boundaries, shadow cascades and spot lights, compare CPU/GPU timing and draw counts. These changes do not establish retail rendering parity, actual FPS gains or full dynamic shadow optimization. No material layout or graphics dependency changes.

# 0.81.5 — Water, Lighting & Vegetation Rendering

Scope: independent renderer improvements on the 0.81.4 source baseline. No copied shaders, visuals, or claims of exact reference-game rendering parity.

## Changes

- Forward water computes its own material response rather than running the entire generic surface shader and then replacing its result. Retains the diffuse material tint; two animated normal samples use explicit gradients, with a distance fade and modest rain response. Schlick Fresnel partitions transmission/reflection; roughness-aware sky sampling and bounded solar glints provide fallbacks.
- The opt-in HDR water path samples the half-resolution opaque color/depth snapshot. Refraction offset is projected from the perturbed normal, limited to five snapshot pixels per axis. Reject foreground/sky depth, reject large discontinuities, fall back to the undistorted sample, and fade at the viewport edge. Depth tolerance grows with half-float precision loss. Thickness uses the approximate behind-surface distance, not a volumetric water mesh.
- Use straight-alpha compositing: reflected, intrinsic and transmitted terms have bounded weights; opaque snapshot color already has distance fog and is not fogged again. SSR confidence only replaces the reflection term. No extra render target. Screen-space effects cannot represent hidden objects or other transparent layers reliably; fallback remains approximate. For valid transmission the snapshot can replace the contribution of an already drawn transparent layer.
- Add a small weather-dependent diffuse bounce floor and less severe baked ambient suppression in the optional legacy lighting mode. Direct and specular sunlight remain separate from ambient and are reduced near the horizon; local lights remain independent. Preserve a diffuse response on both foliage faces, reduce overly glossy leaf cards, and avoid the global rain multiplier that previously also darkened sheltered rooms. These are bounded approximations, not measured visual equivalence.
- Default coverage-preserving mips for static foliage in free-camera/world mode; reserve up to one quarter of the existing color mip budget for tagged foliage rather than increasing it. Streamed grass adds a separate resident extra-mip cap of 4 MiB, reuses cached texture and threshold identities, and reports mip bytes. Original cutoff and same shadow shader remain in use. XRAY_CUTOUT_MIPS=0 disables cutout mip generation; =1 enables static cutout mips for all eligible world materials as before.
- Use radial distance for world fog rather than view-facing clip depth (reduces fog changes during camera rotation), smooth the authored near/far transition, clamp range inputs, avoid unnecessary height-fog work for negligible density and sample local weather at the actual camera. Rain modestly increases existing optional atmospheric extinction; it does not add a new indoor fog volume.
- Skip generic surface work for water, skip unnecessary environment fetches on fully matte surfaces, and skip solar shadow sampling when the incoming solar contribution is negligible. Reflection/refraction HDR features are still opt-in to preserve the lightweight baseline.

## Regression fixtures and verification

- Vegetation cutoff coverage under an 8-byte budget and empty prefix under 7 bytes; blend alpha and color filtering.
- Fog onset ordering and finite bounded output for invalid/extreme inputs.
- CPU numerical reference of water weight conservation and non-opaque forward fallback. This does not execute the fragment shader.
- Existing Naga validation covers the changed WGSL entry points. Run `cargo test -p xray-render` and the viewer-feature tests during the consolidated native validation.

Manual Windows/GPU checks:
1. Compare a water surface at near-normal and grazing view angles, at shorelines, with nearby foreground objects and with the camera moving. Compare defaults against XRAY_WATER_REFRACTION=1 and XRAY_WATER_SSR=1, individually and combined; inspect odd-resolution resizing and HDR fallback.
2. Compare shaded rooms and outdoor surfaces in daylight/night, with local lights and rain. Verify no bright sunlight leak, overbright glossy foliage or double fog.
3. Check grass/trees at several distances, animated leaves and alpha-tested shadows. Compare XRAY_CUTOUT_MIPS=0/1 and measure XRAY_GRASS mip bytes and frame timing.
4. Rotate without moving in fog, test local volumes and weather transitions, compare XRAY_ATMOSPHERE=1/0.
5. Record native frame times and memory (including GeForce 920MX) before/after. Screen-space refraction/SSR may be more expensive; leave disabled if necessary.

No automatic build or runtime test was initiated for this source update. No FPS improvement or exact reference-game fidelity is established.

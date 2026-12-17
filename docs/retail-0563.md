# 0.56.3 — Advanced Retail Rendering & Material Fidelity

Source revision; no automatic build, Rust/WGSL compilation, tests or retail validation performed. Last verified retail run: 0.56.0. See [0.56.1](retail-0561.md) and [0.56.2](retail-0562.md).

## Rendering
- Linear normal mip chain: average tangent vectors, renormalize, keep independent gloss. Odd dimensions include all source texels. Add at most 8 MiB from unused scene headroom, preserve diffuse mip budget and original base dimensions. Height maps and packed terrain atlases remain on their existing paths. Log normal mip bytes.
- GPU exposure: 256 stratified luminance samples (previously 64), 64-lane parallel reduction, mild center weighting and bounded log luminance. Existing adaptation rates and exposure limits retained. Nine-tap weighted soft-knee bloom preserves highlight chromaticity; full scene HDR resolution and bloom target resolution unchanged.
- Sun shadow cascades: resolve nearest first, only skip larger-cascade samples when the remaining blend weight is zero. Same depth bias, maps, sampling and edge blending in exact arithmetic.
- Optional water SSR: refine a valid depth crossing with up to three bisection steps at the existing snapshot resolution, keeping the coarse hit if refinement cannot establish a valid replacement. No longer-range ray budget or reduced resolution; screen-space limitations remain.
- Ambient probes: rank overlapping authored ambient volumes by influence rather than distance-zero ties, retain the eight-probe bound. CPU local environment mixing computes each volume weight once instead of separately for every channel. Preserve flag-specific weighted normalization. No claim of exact retail environment shader parity.
- Existing texture, shadow, LOD and render-resolution settings remain unchanged. No performance gain asserted.

## NPC and dialogue
- Reuse already generated animation variant lists instead of regenerating them for selection and classification. Existing clips, phases, transitions and playback rate unchanged. No new motion import capability claimed.
- Preserve identical duplicate authored character/profile dialogue bindings; reject contradictory records. Avoid dialog catalog scanning when no IDs are needed. Full original Lua conditions and story progression remain incomplete.
- Four new regression tests: normal mip normalization/gloss and budget, overlapping ambient priority, independent local environment flags, identical character records. Not run.

## Validation
Manual-only Windows x64 workflow remains workflow_dispatch, artifact XRay-Rust-0.56.3-Windows-x64-experimental. Test accumulated 0.56.1–0.56.3 changes in a fresh session. Compare same route, resolution, quality, weather and renderer. Verify normal-map shimmer, terrain, HDR transitions indoors/outdoors, cascades, optional water SSR, NPC identities and actual available dialogue gates. Full original lighting/materials, vegetation shading, OMF expansion, exact reflections and all retail scripts remain work in progress. No default aggressive LOD or quality reduction introduced.

# 0.56.4 — Advanced Vegetation, Terrain & Atmospheric Rendering

Goal: retail X-Ray 1.6 visual parity first, extensions second. Source revision, not a validated release. Manual-only Windows x64 workflow remains unchanged in triggering policy; no workflow dispatched. 0.56.0 remains the last confirmed retail build. See previous [0.56.3 notes](retail-0563.md).

## Vegetation and shadows
- Explicit fog, vegetation and wet-material eligibility bits in the existing G-buffer UNORM channel. Forward/deferred shading and SSR distinguish vegetation from other rough or alpha-tested materials. No extra G-buffer attachment or framebuffer bytes.
- Bounded back-lit leaf transmission with authored sunlight/vertex light and shadow visibility; approximate two-sided scattering, not exact retail vegetation shader.
- Low-frequency wind gust and secondary flutter, anchored by the existing bend weights. Identical vertex deformation in color and shadow passes; maximum offsets stay inside the existing padded bounds. No lowered shadow size or triangle budget.

## Terrain and atmosphere
- Preserve the original four-channel terrain weights and per-layer atlas gutters. Use two taps along the dominant footprint for oblique terrain views, wrapping within the same tile. No lower source resolution or new fabricated normal maps. This improves the existing approximation rather than exactly reproducing the retail landscape shader.
- Broader directional scattering in the optional atmosphere path, retaining existing fog, sunlight, shadow terms and sample count. No exact physical or retail atmosphere claim.
- Alpha-weighted linear cloud mipmaps, with trilinear filtering and a separate 2 MiB cap. Base cloud resolutions unchanged; cube and diffuse budgets untouched. Prioritize starting weather clouds. Use depth testing for the sky at the far plane instead of painting over opaque pixels that deferred resolve overwrites.
- Share byte-identical decoded sky cubes and clouds across authored references, including alpha. Skip the redundant second sky/cloud sample when both keyframes resolve to the same texture. Existing reference caps remain; actual memory savings depend on assets and have not been measured. Environment maps use existing cube mip paths; no full new reflection technique in this revision.

## Validation
Four new regression checks: synchronized wind shader bodies, material flag byte round-trip, alpha-aware cloud mips and exact texture deduplication. No Rust/WGSL compilation or test execution performed. Existing shader approximations, authored terrain bump layers, precise weather wind data, full original foliage lighting and real reflections remain incomplete. Default texture/LOD/shadow/render-resolution settings were not reduced.

Use the manually dispatched Windows x64 validation workflow when ready. Expected artifact: XRay-Rust-0.56.4-Windows-x64-experimental. Start a fresh session; compare same route and renderer to 0.56.0. Check leaf lighting with sun behind leaves, fence/glass material separation, moving shadow alignment, oblique terrain, weather transitions, clouds, SSR and logs XRAY_SKY_GPU / XRAY_CLOUDS. No automatic build.

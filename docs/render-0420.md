# 0.42.0 — Native Retail Rendering & Lighting Overhaul

- Resolve authored bump/correction pairs through the pinned XRF material descriptor, unpack channels into a linear normal/gloss texture, and reconstruct a derivative tangent basis in WGSL. No upstream shader code copied. No parallax or full retail deferred lighting. Only opaque/cutout world materials initially; terrain, foliage and animated models retain flat shading. Missing or invalid pairs fall back to flat. XRAY_DISABLE_BUMP=1 disables loading.
- Shared decoded normal maps counted once in scene budget; unique GPU normal allocations counted in payload. Low/medium/high limits 8/16/24 MiB, 128/256/512 px. Existing vertex layout stays unchanged for GPU skinning. Distance fades reduce visible high-frequency normals.
- Bilinear hemisphere lightmap alpha sampling instead of nearest-neighbor at vertices. Not a full per-pixel lightmap implementation.
- Manual Windows validation retained. Two tests authored, not run; WGSL validation not run.

- Opaque diffuse textures receive linear-light filtered mip chains within an extra maximum 16 MiB and remaining scene budget. Trilinear sampling enabled; cutout/blended textures retain base-only sampling to avoid unvalidated alpha coverage changes. Budget usage logged. Normal maps beyond 90 m skip sampling.
- View-dependent approximate gloss response, light-plane texel snapping for the existing local solar shadow map, slope-dependent comparison bias and edge fade. No new point lights, cascades or full indoor light volumes. Object LOD tree surfaces do not receive wind deformation where the descriptor marks them as static.
- Extract normalized frustum planes once per color/shadow pass instead of once per mesh. Seven new regression tests authored in total, not executed; no measured performance gain or successful compilation claimed.

- Preserve authored texture clamp, shadowless and self-lit flags from XRF surface descriptors. Self-lit materials use a bounded visible-color floor (no light emission onto neighboring geometry); shadowless surfaces skip the solar caster pass. Bright emission is capped to 2x in the forward preview rather than reproducing the retail HDR pass. Eight new tests authored, not run.

# 0.43.0 — Native Dynamic Lighting & Advanced Material Runtime

- Read original point/spot lights from the compiled level's light chunk through pinned XRF. Preserve original coordinates and attenuation/cone fields with bounded validation. Weather still owns the sun; compiler radiosity sources are not added as duplicate lights.
- Retain up to 4096 records and select up to eight nearby lights per frame, using a fixed 512-byte GPU uniform. Bounded forward accumulation supports diffuse, range, distance attenuation and cone falloff. No local shadow/portal occlusion, animated lamp controllers or full deferred geometry buffer yet; light leakage and selection changes are possible. XRAY_DISABLE_LOCAL_LIGHTS=1 restores the old lighting path.
- Two regression tests authored, not run; Windows workflow remains manual.

- Authored diffuse detail textures and scale from resolved world surface descriptions; near-field modulated diffuse shading fades from 15 to 55 metres. Shared maps have a separate 4/8/12 MiB quality budget, limited by remaining scene memory. XRAY_DISABLE_DETAIL=1 bypasses loading. Terrain and foliage retain existing behavior.
- Shared THM bump pairs on placed and skeletal NPC models use the existing derivative tangent shading, without changing CPU/GPU skinning vertices. Model normal loading capped to 4 MiB per population pass, 128 px maximum; missing declarations remain flat. Authored model shader behavior is not yet reconstructed.
- Three total new regression tests authored, not run. Deferred G-buffer and parallax remain pending. No build dispatched.

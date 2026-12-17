# 0.43.0 — Native Dynamic Lighting & Advanced Material Runtime

- Read original point/spot lights from the compiled level's light chunk through pinned XRF. Preserve original coordinates and attenuation/cone fields with bounded validation. Weather still owns the sun; compiler radiosity sources are not added as duplicate lights.
- Retain up to 4096 records and select up to eight nearby lights per frame, using a fixed 512-byte GPU uniform. Bounded forward accumulation supports diffuse, range, distance attenuation and cone falloff. No local shadow/portal occlusion, animated lamp controllers or full deferred geometry buffer yet; light leakage and selection changes are possible. XRAY_DISABLE_LOCAL_LIGHTS=1 restores the old lighting path.
- Two regression tests authored, not run; Windows workflow remains manual.

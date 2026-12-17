# XRay-Rust 0.46.0: experimental shadows and atmosphere

## Runtime flags

- XRAY_CSM=1: nested directional shadow maps with 30, 90, 240 world-unit half extents, blended at map edges. This is a concentric approximation to CSM, not a camera-frustum split implementation.
- XRAY_LOCAL_SHADOWS=1: two eligible ranked spotlight maps, 512 square each; point lights remain unshadowed.
- XRAY_HDR=1: deferred opaque lighting plus sky, water, blended meshes and rain into RGBA16Float, then exposure, bloom and tone mapping. UI is composed afterwards. Existing 96 MiB G-buffer/post budget and resize fallback remain.
- XRAY_ATMOSPHERE=1: bounded observer-relative height fog, four shadow visibility samples per fogged fragment and analytic sun disk/halo. Not a full volumetric froxel renderer or screen-space god-ray pass.

Shadow depth payload: 3 x 1024 x 1024 x 4 = 12 MiB; two active 512 x 512 x 4 maps = 2 MiB. This is separate from the HDR budget, excluding allocations and driver overhead. Geometry submission budgets remain 450,000 sun and 120,000 spot triangles in total. With CSM disabled the sun allocation is a single 4 MiB layer; disabled local shadows use a single 1x1 layer. Inactive matrix slots remain disabled in the receiver uniform. Forward remains the default; clouds crossfade authored adjacent weather textures and rain strength affects procedural wind drift.

## Manual validation

Run Windows x64 validation manually. Check shader validation, shadow boundary transitions, two spotlights, HDR water/rain/sky, day/night and cloud transitions, resize beyond HDR budget, forward fallback and UI appearance. No compilation or real GPU testing has been performed for this change.

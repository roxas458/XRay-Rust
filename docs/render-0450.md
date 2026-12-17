# 0.45.0 — Native HDR Rendering & Advanced Post-Processing

- XRAY_HDR=1 requests the deferred path plus an RGBA16Float opaque lighting target; no premature highlight compression. GPU compute estimates log luminance from 64 stratified screen samples, ignores background, clamps exposure 0.35–3.0 and adapts over time without CPU readback. Quarter-resolution bright-pass 3x3 bloom and filmic tone curve composite opaque pixels onto the existing sky; transparent surfaces, rain and UI remain LDR forward. Not a complete HDR scene compositor or HDR monitor output.
- Combined G-buffer and post targets capped at 96 MiB, G-buffer still capped at 64 MiB. 1080p post attachments 16.81 MiB additional; depth, textures, shadows and driver allocations excluded. Oversized resize disables deferred for the session; initialization validation fallback retained.
- One new memory-accounting test and two new WGSL sources included in existing shader validation test. No build or test run.

- XRAY_SSAO=1 enables an eight-tap depth-reconstructed screen-space contact occlusion approximation (no extra texture or full blur pass). Distance and radius checks limit halos and cost; attenuates ambient light only, not direct or emissive contribution. Requires deferred; off by default.
- Optional spot shadow filtering uses four comparison taps, edge fade, and retains the previous eligible light among the three highest ranked spots to reduce selection flicker. Still one shadowed spot, no cubemap shadows. Analytic Fresnel-like sky color response for water and glossy materials, not actual scene reflections or retail environment cubemap convolution.
- Three new Rust tests in total, two shader sources added to existing Naga validation. No tests, builds or benchmarks executed.

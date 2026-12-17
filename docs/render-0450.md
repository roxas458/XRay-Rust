# 0.45.0 — Native HDR Rendering & Advanced Post-Processing

- XRAY_HDR=1 requests the deferred path plus an RGBA16Float opaque lighting target; no premature highlight compression. GPU compute estimates log luminance from 64 stratified screen samples, ignores background, clamps exposure 0.35–3.0 and adapts over time without CPU readback. Quarter-resolution bright-pass 3x3 bloom and filmic tone curve composite opaque pixels onto the existing sky; transparent surfaces, rain and UI remain LDR forward. Not a complete HDR scene compositor or HDR monitor output.
- Combined G-buffer and post targets capped at 96 MiB, G-buffer still capped at 64 MiB. 1080p post attachments 16.81 MiB additional; depth, textures, shadows and driver allocations excluded. Oversized resize disables deferred for the session; initialization validation fallback retained.
- One new memory-accounting test and two new WGSL sources included in existing shader validation test. No build or test run.

# 0.81.3 — Advanced Material Loading & Texture Cache Optimization

Source-only continuation. Retail 0.81.0 took roughly 176 seconds in material/texture preparation; improvement is not yet measured.

- Persist exact nearest-resized level-zero DDS variants keyed by original source bytes, target side and algorithm. Keep original mip requests distinct. Use the existing nearest sampling, preserving alpha and lightmap channels; no substitution with lower-quality authored mips.
- New dds-v3 directory has 1024 direct-mapped slots (previously 256), each up to 4 MiB plus header: theoretical payload cap 4 GiB. Old dds-v2 cache is untouched; first run of the new cache is cold. SHA-256 validates source identity and record payload; disk hits still read/hash source bytes. Read record payload directly rather than copying a full serialized buffer.
- RAM budget 32 MiB (previously 16 MiB), maximum 1024 entries; normalized logical path and request key, session-local immutable installation assumption. Reuse an existing full level-zero RAM entry for another target size and retain originals up to 4 MiB opportunistically. Cache size is retained pixel accounting, not total process RSS.
- Pass final texture-side cap to the batch loader. Use sized requests for regular world materials, lightmaps, terrain layers, impostors, detail textures, placed objects, grass and archive texture promotions. Preserve full terrain base/mask for the CPU fallback.
- Decode normal/gloss only for retained output texels, mathematically equivalent to nearest shrink after full pair conversion. Full original DDS inputs still decoded on cold misses; no new native compressed GPU path. Height data resized before conversion. Terrain atlas uses a 256-entry linear-light lookup table and shares bilinear coordinates for four mask channels.
- XRAY_DDS_SLOW (up to 64 records, threshold 100 ms) and XRAY_DDS_TIMING report source, decode/resize and disk/hash phases; no per-resource claim without runtime data.
- Five added regression fixtures cover key/slot isolation, exact nearest texels, reuse of full RAM data, batch cap propagation and sized normal equivalence.

Validation in 0.82.0: compile, run tests and compare cold/warm runs on the same retail installation and quality settings. Check 40–51% loading stage, cache hit rates, material fallback count, alpha, lightmaps, terrain, normal/gloss and peak RAM. No cold/warm speedup, measured RAM reduction or real-game visual parity confirmed. No build/test started.

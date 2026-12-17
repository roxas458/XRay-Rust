# 0.81.1 — Critical NPC Loading & Animation Performance

Retail 0.81.0 log: NPC preparation 410.963 s; stalker_bandit_3_face_1.ogf 272.129 s and stalker_bandit_3_face_3.ogf 110.559 s. Cache hits 1, reads 90; 6 skeletal models, 18 legacy models; 15 of 24 slots without idle. CPU preparation 667.163 s and GPU 6.596 s. This identifies slow models but does not establish the exact slow operation inside either asset.

- Legacy NPC preparation reads/ packs OGF and resolves banks once per fallback batch, not once per clip. Embedded precedence remains intact. Single-clip CLI retains its former 90-sample ceiling.
- NPC fallback is limited to 768 KiB per model, 12 sampled frames per clip, eight requested clips, 300,000 attempted vertex samples and 500,000 attempted bone frames per model. Reserve per-clip bytes, reject undersampled multi-frame motions rather than label a rest pose an animation. Caps are logical work estimates, not wall-clock deadlines. Failed attempts consume work quota.
- The shared 32 MiB animation pool is apportioned by remaining visual slots. This reduces early model starvation, but may omit some clips or rigs. Preserve original exact resources. Generic idle/walk/run and current authored state requests first; only primary/current authored clips attempted on fallback. Secondary fallback variants are omitted from startup; no runtime background loader has been implemented. Existing nearby/named visual ordering and 24-slot limit remain.
- Increase parsed OMF LRU from 8/32 MiB to 16/64 MiB source-size accounting. Decoded heap and peak RAM can exceed these figures; memory trade-off needs profiling.
- Add XRAY_OMF_READ, XRAY_NPC_SKELETAL_FALLBACK, XRAY_NPC_LEGACY_PREP, XRAY_NPC_CLIP_LOAD, XRAY_NPC_LEGACY_DEFERRED. Two unit fixtures cover work/sample limits and animation pool admission. No build/test executed.

Validate at consolidated build: exact two bandit models, per-clip timings and fallback reasons, idle availability, load time, RAM and animation quality. Full T-pose resolution, actual speedup and asynchronous streaming are not claimed.

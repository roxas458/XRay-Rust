# 0.94.0 development: streaming stability

Initial patch: preserve outstanding worker request on unrelated response; recheck full pending allocation against residency budget on each frame; saturating accounting and strict capacity checks. Add separate logical CPU/GPU payload accounting API and four regression tests. No driver-level memory telemetry or device recreation is implemented by this patch. No build or test execution.

Second patch: wire streaming memory into periodic renderer logs; exclude the retained shared CPU base from additional prepared payload using Arc identity. GPU totals include pending allocations. Worker-in-flight payload, coarse textures, driver overhead and other renderer allocations are not included in this streaming-only report. One additional regression test; not executed.

Third patch: integrate a bounded vertex/index buffer reuse pool into moving vegetation. Exact usage matching, best-fit capacity (up to 2x request), 16 MiB and 128 idle entries; reuse only retired regions, queue writes before subsequent draws. Pool is owned by the grass renderer, not shared across devices. No full device recreation, no global buffer allocator. Added capacity regression fixture; compilation and GPU validation deferred.

Fourth patch: explicit idle grass-buffer and promoted texture release on surface OOM; drop pending GPU upload, restore coarse bindings, reset streaming statistics, log surface recovery. OOM still terminates safely; no claim of actual device-loss recovery. Existing surface reconfiguration retained. Full engine Windows validation remains manual. No build/test execution.

## 0.94.0 source integration checkpoint

Workspace version and README metadata updated. Full-engine workflow remains unchanged: manual Windows x64, all features, xray-rust.exe and experimental ZIP. Cargo.lock is not tracked at this revision; existing workflow generates it when absent. Source review only: no compilation, test execution or GPU validation. Full device recreation remains outstanding. The idle pool is bounded independently of active geometry; it is not a global VRAM cap.

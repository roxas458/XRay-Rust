# 0.94.0 development: streaming stability

Initial patch: preserve outstanding worker request on unrelated response; recheck full pending allocation against residency budget on each frame; saturating accounting and strict capacity checks. Add separate logical CPU/GPU payload accounting API and four regression tests. No driver-level memory telemetry or device recreation is implemented by this patch. No build or test execution.

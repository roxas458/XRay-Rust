# 0.79.1 — Surface Footsteps & Audio Stability

Continuation of 0.79.0. OpenXRay e973013044fd9afcfa4eb214a811988d14b71a0d, src/xrGame/material_manager.cpp and step_manager.cpp are the behavioral reference. Independent Rust implementation.

- Resolve actor material from the authored section, and select the original pair for each actual CFORM ground material ID. Last matching pair wins; no guessed material name or sound. Ambiguous IDs excluded. Load only cached original sounds in a separate 8 MiB bank. Explicit selected footstep override takes priority; missing surface sounds remain silent. Query actual ground only when a step is due, not every rendered frame. Step timing still uses experimental distance-based cadence, not animation contacts. NPC footsteps and collision sounds remain pending.
- Do not accumulate airborne distance on landing. Reset surface sound variation on time restore. Ambient scheduling prioritizes the most overdue channel to avoid starvation under the four-event cap.
- Raise decoded menu clip budget from 24 to 48 MiB and UI audio bank from 32 to 56 MiB (8 MiB spare when music fills its cap). The earlier retail test reported menu decoded cache budget exceeded. Existing bounded decode/decimation remains; not a streaming implementation and not verified on retail. Higher cache can increase memory use.
- Three regression tests added (surface rotation, airborne distance, ambient fairness); not run.
- Manual Windows compilation and fresh game validation required. Inspect XRAY_SURFACE_STEPS and XRAY_MENU_MEDIA, test several actual surfaces, jumping/landing, menu playback and ambient sound. Last verified CI 0.70.1. No automatic dispatch. Full original physics/audio parity is not claimed.

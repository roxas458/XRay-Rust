# 0.81.0 — Full Engine Stability & Native Build Validation

Consolidated candidate after 0.80.1–0.80.9. This source document records the verification plan, not completed test results.

## Integration
- Reviewed workspace dependency manifests (13 packages), pinned XRF revision, existing Windows MSVC build procedure and ten WGSL sources in the Naga validation fixture. No dependency upgrade or original DLL integration.
- Extended check-runtime and its existing regression test to write/read a real format-2 .xrsave in an isolated temporary directory, verify restored story markers, canonical item ownership and no duplicate quest reward.
- Keep binder path comparison explicit; update English/Russian release metadata and correct shader count.
- Windows workflow starts on the release-specific validation-note path, retaining manual dispatch for subsequent runs. Normal source pushes remain excluded.

## Required CI evidence
1. Cargo metadata and dependency tree; generated lockfile if absent.
2. All-target/all-feature cargo check for x86_64-pc-windows-msvc.
3. Base workspace and all-feature workspace tests, including the ten-shader Naga validation and synthetic cross-subsystem gate.
4. Release compilation, executable version, check-demo, check-runtime, package SHA-256 and successful artifact upload.

A queued/running/failed workflow is not a validated binary. Consult the exact commit's Actions run and diagnostic logs. The pinned toolchain and dependency availability still require execution.

## Retail validation on a Windows machine
Use a successful experimental package and separately installed Call of Pripyat 1.6.02. See windows-runtime-validation.md and scripts/Test-RetailPerformance.ps1. Run a fresh Zaton session, verify menu responsiveness, CPU/GPU loading progress, cold/warm DDS caches, NPC animation and movement, collisions, inventory and authored dialogues, audio, save/reload and exit. Capture complete logs and repeat the same route at fixed resolution for FPS and sampled RAM. Do not compare loading or menu frames with gameplay.

Limitations: no interactive GPU/audio or retail installation in CI; full campaign, inter-level player transfer, original .sav compatibility and exact retail parity remain incomplete. No measured FPS, RAM or leak-free claim. This is an experimental engine candidate, not a finished replacement for the original game.

## Subsequent manually requested validations

- 0.88.0 (2026-12-19): requested one Windows x64 validation run for the shader runtime and GPU resource management milestone. This entry triggers the existing release-specific workflow; it does not change automatic build policy or engine source code.

- 0.88.0 retry (2026-12-19): run #22 failed during native target checking with seven E0599 diagnostics. Restored six previously existing State methods from 0.85.0 in the renderer; requested a fresh validation of the corrected revision. Test and package status remain pending.

- 0.88.0 retry after run #23: fixed E0689 by explicitly typing the UI byte budget as usize; request validation of the corrected revision. Results pending.


Windows x64 validation requested for 0.99.0 runtime stabilization (2026-12-21).

Retry 0.99.0 Windows validation after bounded post-step support sweep.

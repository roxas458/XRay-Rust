# 0.99.0 — Shared Resource Runtime & Engine Lifecycle Audit

Baseline: XRay-Rust [9c228b540](https://github.com/roxas458/XRay-Rust/commit/9c228b5402892779ee54b5f7a77ecaeb7ce2ad6a), workspace 0.98.0.
Architecture reference: [OpenXRay 6ed63c07](https://github.com/OpenXRay/xray-16/tree/6ed63c076168a0763c57822ff9ed9982554be636/src).
The reference source directory tree and selected header declarations were reviewed. This is a subsystem-level inventory and targeted audit, not a complete class-by-class/source-code review or claim of behavioral equivalence. The new implementation is independent Rust with synthetic test fixtures.

## Integration map

| Reference area / representative declaration | Existing Rust components | 0.99.0 status and next validation gate |
| --- | --- | --- |
| xrCore, xrCommon / xr_resource | xray-core, xray-vfs, xray-formats, xray-resources | New generic weighted cache; measure retained and transient payloads separately. |
| xrEngine / CRenderDevice | xray-core::time, root session, xray-render::gpu | Existing fixed-step and session clocks retained; shared worker shutdown integrated with renderer. Verify input and frame transitions. |
| xrGame, xrServerEntities / CALifeObjectRegistry | xray-game::objects, xray-game::lifecycle, Registry, xray-alife | Existing catalogs, snapshots and trackers retained; distance arithmetic corrected in Registry. Full object lifecycle validation outstanding. |
| xrAICore | xray-alife navigation and simulation | Inventory only; simulation and animation rules unchanged. |
| xrCDB, xrPhysics / CPHWorld | xray-physics, Rapier3D | Existing controller, support cache and fixed-step interpolation retained. No new physics behavior assumed. |
| xrScriptEngine | xray-script, mlua/LuaJIT | Existing scripting contracts retained; no new APIs or copied scripts. |
| xrUICore / CUIWindow, CUITextureMaster | xray-ui runtime, atlas/cache, optional egui/wgpu | Common eviction and byte accounting; keep existing dimensions/revision checks, upload throttling and texture IDs. Validate both GUI and headless modes. |
| Layers / CResourceManager, xrMaterialSystem, xrParticles | xray-render, xray-upstream, xray-resources | Shared decoded-image CPU cache and worker cancellation; no new shader effects, content or GPU-device recovery. |
| xrSound / CSoundRender_Core | xray-audio, Kira | Existing bounded audio bank and playback; unchanged here. |
| xrNetServer, xrGameSpy, xr_3da, tools and editors | Host/platform and external tool boundaries | Inventory only; no full network or editor implementation. |

Reference headers inspected: `src/xrCore/xr_resource.h`, `src/xrEngine/device.h`, `src/Layers/xrRender/ResourceManager.h`, `src/xrGame/alife_object_registry.h`, `src/xrPhysics/PHWorld.h`, `src/xrUICore/Windows/UIWindow.h`, `src/xrUICore/XML/UITextureMaster.h`, `src/xrSound/SoundRender_Core.h`. These establish subsystem ownership concepts, not implementation instructions; no upstream code or game assets copied.

## Shared runtime contracts

- `xray_core::cache::BudgetCache` uses a key index and recency index, both ordered maps. Access and each eviction are logarithmic in entry count (key comparison costs excluded). Zero byte or entry budgets disable retention; oversized admission leaves existing entries intact; shrinking limits evicts least-recently-used entries only. Explicit removal/clear is distinct from pressure eviction in diagnostics. Saturating counters and stamp rebasing avoid timestamp wrap errors.
- `ResourceManager` uses the common cache for bounded Arc byte payloads instead of clearing every record on pressure. Explicit invalidation and budget changes do not revoke client-held references.
- UI texture cache retains existing public interface and byte estimates, revision-based reuse, upload budgets and dimension checks. Same-size image changes keep the current handle.
- Decoded-image cache keeps its original RAM cap, maximum per-image admission size, request variants and disk-cache format, but no longer scans the full RAM cache on lookup. Existing decode return values still own pixels; no zero-copy claim. Disk cache behavior and source invalidation policy unchanged.
- Renderer archive worker close drops request and response channels, clears pending state, and cooperatively cancels between source read, preparation and response phases. In-progress I/O or mip generation cannot be forcibly interrupted. GPU memory failure remains a safe-exit path, not device recovery.
- Registry distance checks widen finite coordinate inputs before squaring. Removed identities remain tombstones. No gameplay parameters or rules changed.
- All existing save fields, format version and external dependency versions are preserved. No new third-party dependencies, original runtime DLLs or copied upstream implementations. The additional dependency edges are between workspace crates.

Each cache retains its own budget rather than imposing a global process budget. Accounting covers charged payloads, not metadata, GPU driver allocations, live client handles, or temporary decode allocations. Index metadata increases; actual CPU/RAM/VRAM impact requires profiling.

## Regression tests and manual build gate

20 new synthetic tests cover cache admission, recency, counters, replacement, byte/entry caps, overflow, invalidation, handle lifetime, cross-module consistency, registry distance validation and worker shutdown. Existing tests updated to the same API and eviction contract.

No Rust compiler, cargo build, test execution, GPU timing, game-content validation or automatic workflow dispatch was performed for this update. No claim of complete engine or specific game equivalence.

Before distributing Windows x64:
1. Manually dispatch existing `windows-validation.yml` at the intended commit, or run its pinned-toolchain workspace checks/tests locally (including all features and native UI).
2. Review generated lockfile, resolved dependency graph and applicable third-party notices. Existing `THIRD_PARTY_NOTICES.md` governs upstream attribution. A complete resolved transitive license review remains outstanding.
3. Exercise the engine on original/synthetic test scenes: resource churn, repeated scene close, renderer memory pressure, pause/resume, physics interpolation and save round trip.
4. Measure CPU time, memory payload and actual RAM/VRAM on the target machine. Verify the executable version and package manifest before publication.

## Follow-up within 0.99.0 — Engine Object Lifecycle & Subsystem Integration

### Implemented

- `xray-game::lifecycle::Tracker` now reuses two bounded sorted observation vectors. Validate the entire incoming snapshot before replacing current state. Preserve the existing deterministic contract (removals before additions/updates, stable ID ordering) via two merge passes. There is no new simulation or authored behavior.
- `xray-core::event_queue::EventQueue` provides bounded FIFO batch admission, explicit discard/reset, and diagnostic counts. The existing renderer lifecycle consumer admits an entire observed transition batch or rejects it and stops that consumer, while native lifecycle projection continues. This does not make executed callbacks transactional. The Lua UI event wrapper shares the queue storage and preserves its adjacent-change coalescing policy. A queue delivery count means removal from the FIFO, not successful callback completion.
- A single `Session::presentation_sample` returns the presentation pose and measured-motion metadata. Renderer camera and skeletal body use the same sample. External position edits and invalid poses suppress stale velocity before the next physics step; explicit restore and reset clear the relevant timing/kinematics. The standing restore API delegates to the existing pose-aware restore. Successful UI load clears input edges and presentation time baselines.
- `xray-core::bounded_io` centralizes capped reading, capped serialization buffers and same-directory staged file replacement. Save/preferences serialization fails before exceeding its buffer limit. The VFS loose-file read consumes the existing bounded helper. Temp-name collisions are retried; failed writes clean up only the temp created by this call, without deleting the prior destination. Files are synced before rename; directory-entry durability after power loss is not guaranteed.
- The save payload and format version 2 stay unchanged. Existing session load validation remains; the entire multi-subsystem restore is not a new fully atomic transaction.
- Added 23 new synthetic tests for snapshot ordering and reuse, queue admission and reset, typed Lua dispatch, finite presentation samples, equivalent restore paths, bounded I/O, save wire-format stability and preserving a previous slot after validation or staging failures.

### Validation limits

No new third-party dependencies, copied upstream implementations, game content or original runtime DLLs. No Cargo build, compilation, test execution, Windows artifact, or GPU/CPU/RAM/VRAM benchmarks were performed. The source-level reuse and bounds are not measured performance gains. The existing toolchain and manual build instructions apply. The changes above address a subset of this integration milestone, not complete engine or game equivalence.

## Follow-up within 0.99.0 — Engine Runtime Stabilization & Native Subsystem Validation

Baseline: `dfaca89cf362473968dcc42d9e9f6399549d1212`. Scope: independent engine infrastructure, not game-content reconstruction. Keep the module reference map and current Rust runtime dependencies.

### Runtime changes

- `xray-core::background::Task` separates latest progress (one UTF-8-bounded label, monotonic validated fraction) from exactly one terminal result. The deferred session loader uses it rather than an unbounded progress channel. Owner drop requests cancellation without joining a worker; pending completion is discarded. CPU preparation callbacks propagate cancellation between stages, including material-batch error handling. Neither blocking resource reads nor GPU initialization can be interrupted mid-operation.
- Lua binder reconciliation releases dropped registry keys with the pinned mlua API. Callback failure clears native binder ownership and pending attachment references and disables writes. No additional scripted lifecycle callbacks run on this failure path. This does not roll back earlier successful callbacks or arbitrary Lua-owned references.
- Runtime restore prepares validated timer values and zone membership before native scene mutation, and applies that plan without a second fallible timer/zone check. Format 2 is unchanged. The overall multi-subsystem save restore is not yet a fully atomic transaction.
- Successful animation restore resets the presentation stamp and upload clock and hides old actor/NPC meshes and shadows until new simulation samples are rendered. A brief visibility delay before the next animation update is expected; no extra GPU allocation is required.
- Ten new synthetic regression tests cover coalesced progress and terminal delivery, invalid progress, cancellation and drop, worker failure, Lua reference reclamation and failure cleanup, transactional preparation of timer/zone restore state, and player visual invalidation.

### Remaining manual validation

Use the existing Windows x64 validation workflow with its manual trigger. First check workspace/all-feature compilation and run tests; then test window exit during preparation, repeated startup and resource release, callback errors with synthetic scripts, save round-trips and restored animation/shadow state. Measure CPU, RAM and VRAM before drawing performance conclusions. No automatic workflow dispatch, build, test execution, game-content validation or measured benchmark was performed. No new dependencies, original runtime DLLs or copied upstream implementations.

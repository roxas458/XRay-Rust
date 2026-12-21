# XRay-Rust — historical development notes

## 0.99.0 — Shared Resource Runtime & Engine Lifecycle Audit

- Unify independently bounded resource, UI and decoded-texture CPU caches on a common ordered-index LRU with byte and entry limits, deterministic eviction, explicit invalidation and diagnostics. Close texture preparation channels on shutdown and GPU memory failure without blocking the render thread; reject overflowing entity-distance calculations. Author 20 new synthetic tests and revise cache/worker tests. Existing dependency versions, data formats and saves unchanged; manual validation pending. [Audit and build gates](integration-0990.md).

### Follow-up: Engine Object Lifecycle & Subsystem Integration

- Reuse bounded lifecycle snapshot buffers and merge ordered transitions; use a common bounded event FIFO for script consumers with all-or-none capacity admission and reset diagnostics. Pair presentation pose with motion metadata and reset old timing/input on successful restore. Share bounded reads, serialization and staged replacement across save, preferences and VFS paths. Author 23 additional synthetic regression tests. Save format and external dependencies unchanged; compile/test/benchmark pending. [Integration audit](integration-0990.md).

### Follow-up: Engine Runtime Stabilization & Native Subsystem Validation

- Replace unbounded session progress delivery with a latest-value mailbox and a separate single-result channel. Check cancellation between CPU preparation stages and stop on window exit. Release deferred Lua registry roots and clear native binder ownership on failure. Prepare validated campaign timing/zone state before scene mutation and invalidate old NPC/player presentation on restore. Add 10 synthetic regression tests (not executed). No dependency or save-format change; Windows validation remains manual. [Integration audit](integration-0990.md).

## 0.98.0 — Advanced Character Controller & Physics Architecture

- Add validated generic character-controller tuning, collision-resolved horizontal velocity, fixed-step pose history, support-query reuse keyed by collision-world identity/revision, and a shared camera/body presentation pose. Character animation samples measured physics speed rather than frame-to-frame graphics displacement. Author 28 new synthetic regression tests and revise one animation test. Existing dependency versions and save payload format retained. No build, test execution or performance measurement. [Notes](controller-0980.md).

## 0.97.0 — Unified Engine Clock & Simulation Lifecycle

- Introduce dependency-free frame and fixed-step clocks in xray-core and use them in physics and the renderer. Bound simulation batches, preserve fractional time, reject invalid deltas, suspend transient input on lifecycle interruptions, and record clock diagnostics. Workspace version and README badges updated; 16 synthetic regression tests authored. No compilation or tests executed. [Notes](runtime-0970.md).

## 0.96.0 — Character Rendering & Skeletal Pose Validation (development series)

- Recorded in [character development notes](character-0960.md). Generic numerical pose validation, bounded atomic layer blending, hierarchy and palette finite checks. No build or test run for that stage.

## 0.94.0 — Advanced Graphics Resource Management & Rendering Stability

- Bounded vegetation geometry buffer reuse, streaming reservation revalidation, shared CPU payload accounting and explicit optional resource cleanup. Full device recreation remains outstanding; Windows compilation and tests pending. [Notes](render-0940.md).

## 0.93.0 — Native UI Rendering & Performance Optimization

- Add an optional independent wgpu UI backend using the existing egui-wgpu 0.27.2 and wgpu 0.19.4 stack, ordered mesh batching and HiDPI viewport validation, a preflight ledger for font/image texture deltas and explicit resource budgets. Reuse egui's color-independent text geometry, derive caret/selection from the full galley, update same-size atlases in place and avoid duplicate widget traversal in the non-modal case. Add an offscreen independent example, extend regression tests and prepare a manual-only Windows UI workflow. Existing game screens and engine rendering are unchanged; no builds or tests executed. See [architecture and verification](ui-0930.md).

## 0.92.0 — Full UI Runtime Integration & Pre-Build Audit

- Add an independent egui input surface with focus ownership, pointer capture, clipboard routing, caret placement and per-action Lua event snapshots. Add grapheme-cluster navigation and bounded IME preview/commit, cancel composition on focus changes, and throttle texture uploads optionally per frame. Extend regression coverage and the asset-independent example. Existing game screens are unchanged. Windows UI-only validation is requested separately from ordinary development pushes. [Audit and build scope](ui-0920-validation.md).

## 0.91.0 — Advanced UI Integration & Runtime Stability

- Extend independent UI runtime with time-driven opacity/translation and inherited alpha, bounded UTF-8 single-line text editing, stable keyed list selection, press/release identity validation, typed text/key Lua events and bounded FIFO dispatch, dynamic texture budget/device limits and cache diagnostics. Connect an opt-in, read-only generic inspector to the renderer frame loop using live viewport and frame interval plus a cached RGBA8 image estimate. Add 13 regression tests and update the asset-free example. Existing game screens are unchanged; no build or test execution. [Architecture and manual validation](ui-0910.md).

## 0.90.0 — UI Runtime Integration & Rendering Optimization

- Add virtualized lists, tab strips, nested clipped scroll containers and independent sprite widgets. Bind tab panels and checked, numeric and language settings to the existing validated settings model. Add a bounded typed Lua UI event handler, reusable layout scratch buffers, constant-time modal subtree membership, named font aliases and an RGBA8-budgeted LRU texture cache. Update the asset-free integration example and add 14 regression tests. Existing game screens have not migrated; no build or test execution. [Architecture and manual validation](ui-0900.md).

## 0.89.0 — Complete UI Runtime

- Add an independent, bounded XML widget runtime with six widget types, local geometry, clipping, typed values, focus traversal, pointer capture and modal input routing. Provide a generic egui adapter and an asset-free example. Expand deterministic grid packing to 2,048 entries, using row bitmasks, per-footprint search cursors and viewport culling in the generic item grid. Add 15 regression tests. Existing game screens still use their current layouts; no build or test execution. [Architecture and manual validation](ui-0890.md).

## 0.88.0 — Advanced Shader Runtime & GPU Resource Management

- Route camera/shadow material passes through a typed plan, cache validated per-device scene variants by target format, distinguish mip policies and normal-atlas usage, prepare archive and RAM diffuse promotions on a bounded worker, upload complete rows under a per-frame cap before changing the binding, restore coarse bindings on eviction, validate DDS mip extents, resolve explicit bump sampler pairs, and reuse visibility decisions across streaming and camera draw preparation with optional parallel CPU evaluation. Add 15 net regression fixtures. No compilation, test execution or automatic builds; arbitrary legacy material passes, global VRAM accounting and performance remain unverified. [Architecture and manual validation](render-0880.md).

## 0.87.0 — Advanced Materials, Lighting & Atmospheric Rendering

- Preserve resolved additive/multiply material families in independent ordered blend pipelines, reduce duplicate local lighting work and stabilize eight-light ranking, choose shadow texture resolution with a separate allocation estimate and optional four-tap PCF, integrate bounded exponential height fog, add sky horizon haze, correct water sampling at odd resolutions, refine SSR and reject snapshot depth discontinuities in SSR/SSGI, cache the CPU BRDF LUT and use fixed-size probe selection, bound vegetation base texture and geometry payload. Add eleven regression fixtures and expand existing tests. No compilation, test execution or automatic builds; authored shader factors, actual performance and visual compatibility remain unverified. [Architecture and manual validation](render-0870.md).

## 0.86.0 — Next-Generation Native Rust Renderer

- Consolidate the Forward/Deferred/HDR camera passes in an ordered logical frame graph, unify screen attachment allocation and fallback with recovery on resize, reuse camera draw packets and coalesce contiguous index ranges, separate opaque snapshots from screen-space effects, add optional HDR FXAA and two-pass quarter-resolution bloom blur, reuse texture-stream candidate/victim arrays and preflight original material extents. Add nine regression fixtures (three old budget fixtures replaced by consolidated coverage). No compilation, tests or automatic builds; timing and image parity remain unverified. [Architecture and manual validation](render-0860.md).

## 0.85.0 — Data-Driven Inventory & Lua Runtime Integration

- Add opt-in configuration-driven repair and modification requests, bounded typed read-only Lua quotes, explicit confirmation and native stale-state/funds/ownership/dependency/mass checks. Persist individual installed modifications in optional format-2 metadata, derive effective weight from installed effects, expose installed identities through Lua and generic inventory UI. Bind service providers and normalized relationship pricing to the online A-Life trader identity; no guessed neutral relation or default repair formula. Add regression fixtures without compiling or executing tests. Proprietary callback conventions and unresolved dynamic prices remain unsupported. [Integration and manual validation](inventory-0850.md).

## 0.84.1 — OpenXRay Architecture Compliance & Inventory Correction

- Audit 0.84.0 against subsystem boundaries in OpenXRay 1.6. Remove inferred passive wear, reinforcement effects, default merchant services and guessed condition/portion valuation. Preserve bounded instance state, portions, inventory transactions and format-2 metadata. Load and validate configuration-defined modification graphs without executing unavailable callbacks. Imported traders no longer receive fallback preview or averaged reputation prices. Explicit repair rules remain available to independent engine providers only. Regression fixtures updated and extended; no compilation, tests or automatic builds. [Audit](inventory-0841.md).

## 0.84.0 — Advanced Inventory, Equipment & Trade Simulation

- Add bounded per-instance condition and reinforcement, active-time equipment wear, transactional repair/reinforcement services with stale quote and reachability checks, condition/portion-sensitive prices and merchant condition limits. Import optional LTX condition and portion settings. Preserve item identity during partial use, expose state through the existing Lua object record, and extend format-2 saves with optional validated metadata. Eleven regression fixtures added. No automatic build or test execution; generic services are not a full retail upgrade system. [Notes](inventory-0840.md).

## 0.83.0 — Advanced UI Runtime & Resource Compatibility

- Optional visual grouping of matching non-equipment items, retaining per-item action IDs, individual prices and trade confirmation. Bound grid occupancy allocation by visible dimensions and cap tile height. Support edge-based XML rectangles and inherited visibility; preflight DDS decoded size before allocation and discard out-of-atlas font glyphs. Select task markers on the map, retain a current dialogue line when history is nonempty and prevent redundant equipment actions. Five new regression fixtures; no compilation or test execution. [Notes](ui-0830.md).

## 0.82.0 — Gameplay UI & Inventory Resource Integration

- Route the independent gameplay UI through mounted resource helpers; render a responsive bounded multi-cell grid for the player's and partner's items, optional item icons, equipment drag-out, map-backed radar and compact vitals. Keep explicit trade confirmation and authoritative action validation. Prioritize gameplay textures within the existing memory budget and report icon/map readiness. Add two grid regression fixtures and extend the transition fixture. No compilation or tests performed; manual Windows validation pending. [Notes](ui-0820.md).

## 0.81.9 — Full Integration & Pre-Build Audit

- Review the 0.81.1–0.81.8 integration surface. Restore incidental NPC patrols from their startup selection and saved route rather than the overwritten session's transient target; reject degenerate saved edges. Enforce native task completion authority in campaign and dialogue effects, prune malformed authored dialogue graphs at installation, avoid redundant full-size texture copies and mip lookup-table rebuilds, and defer skinning command encoder allocation until a compatible mesh is visited. Six new regression fixtures and an extended synthetic integration gate. Native save format remains 2. No build or test execution; Windows x64 validation is reserved for 0.82.0. [Audit](stability-0819.md).

## 0.81.8 — Advanced Lua, Quest & World Interaction Stability

- Campaign Lua task authority, contextual callback errors, bounded trigger effects, patrol anchor restoration and holder occlusion checks. Four regression fixtures added; not executed. [Notes](stability-0818.md).

## 0.81.7 — Advanced NPC Behavior & A-Life Stability

- Bounded authored patrol branch selection, stable endpoint behavior, locomotion hysteresis, root-motion reset after rerouting, animation entry carry-over and finite crossfade timing. Live dialogue and trader interaction respect static occlusion and current reachability; malformed dialogue graphs are skipped. Added five regression fixtures. Builds and test execution deferred until 0.82.0. [Notes](stability-0817.md).

## 0.81.6 — Inventory, HUD & Interface

- Independent inventory and HUD for native sessions, with searchable paged ownership lists, item use and equipment, drag targets, explicit trade confirmation, bounded virtual item profiles, camera-relative radar and saved radiation state. Added nine Rust regression fixtures. Native build, tests and device validation are deferred. [Notes](stability-0816.md).

## 0.81.5 — Water, Lighting & Vegetation Rendering

- Independent water shading with Schlick Fresnel, bounded absorption, depth-tested refraction, weighted SSR/environment fallback and single compositing of fogged opaque samples. Improve indoor diffuse bounce and foliage lighting, avoid rain-induced global darkening, use radial fog, and generate coverage-preserving static foliage and streamed grass mips within explicit budgets. Six added numeric/CPU regression fixtures; existing Naga shader validation and native GPU tests remain pending. [Notes](stability-0815.md).

## 0.81.4 — Advanced CPU & GPU Performance Optimization

- Adaptive spatial partitioning, conservative portal seed validation, bounded draw-range bridging, cheaper HOM coverage, optional fast profile with reduced shadow budget and earlier LOD/NPC pose throttling, and CPU/GPU diagnostics. Five added regression fixtures. Native build and retail measurements pending. [Notes](stability-0814.md).

## 0.81.3 — Advanced Material Loading & Texture Cache Optimization

- Cache final nearest-resized DDS variants, expand bounded disk/RAM storage, avoid redundant source reads on compatible RAM hits, pass material size budgets directly to the loader, decode only retained normal/gloss texels and share terrain sampling calculations. Add five regression fixtures and bounded texture timing diagnostics. Native build and retail measurements pending. [Notes](stability-0813.md).

## 0.81.2 — Native Skeletal Animation & T-Pose Fix

- Map unique bone names, normalize near-unit skin weights, retry original locomotion candidates, adapt sample counts to memory, prioritize active authored states and preserve a valid base pose during missing-idle and channel failures. Four new regression fixtures. Build and retail validation pending. [Notes](stability-0812.md).

## 0.81.1 — Critical NPC Loading & Animation Performance

- Batch fallback clips per OGF and bank set, bound attempted vertex/bone work and per-model allocation, prioritize active authored states, expand OMF cache and add clip/fallback diagnostics. Two regression fixtures; build and retail timing pending. [Notes](stability-0811.md).

## 0.81.0 — Full Engine Stability & Native Build Validation

- Consolidated source review, consistent release metadata, cross-subsystem save-file round trip in the runtime smoke gate, and a release-specific Windows CI trigger. Windows build and retail test results are not established by this source commit. [Notes](stability-0810.md).

## 0.80.9 — Advanced Original UI, Save System & Runtime Stability

- Validate saved story and NPC cross-references, preflight actor zone restoration, share animation restore rules, invalidate overwritten slot metadata, repair menu focus, PDA filtering and live HUD holder positions. Six new regression fixtures; consolidated validation pending. [Notes](stability-0809.md).

## 0.80.8 — Advanced Lua, Quest & Dialogue Stability

- Reconcile changed binder factories, release initialized Lua source buffers, protect internal story markers from Lua writes, validate dialogue links and task grants, and retire terminal campaign timers. Seven new regression fixtures; consolidated validation pending. [Notes](stability-0808.md).

## 0.80.7 — Advanced Physics, Collision & Audio Stability

- Reject obstructed NPC capsule updates, validate crowd and overlap inputs, synchronize restored player proxies, remove obsolete object colliders, bound weather interpolation and ambient scheduling, and skip inaudible spatial voices. Eight new regression fixtures; consolidated validation pending. [Notes](stability-0807.md).

## 0.80.6 — Advanced Rendering, Lighting & Graphics Stability

- Depth-coherent opaque snapshots, conservative visibility fallback, consistent local-light ranking, safer shadow and atmosphere inputs, sky blending and bounded water reflection work. Five new regression fixtures; compilation, shader validation and retail GPU measurements deferred. [Notes](stability-0806.md).

## 0.80.5 — Advanced Animation, NPC & A-Life Stability

- Bounded static A* route cache, backtrack to last graph node before new planning, clear stale job routes and offline locomotion, consistent looping clip endpoints and per-actor GPU palette packing. Prefer authored identities within compatible model quotas, report missing visual coverage. Four regression fixtures; consolidated validation pending. [Notes](stability-0805.md).

## 0.80.4 — Resource Residency & Memory Stability

- Correct retained staging accounting, reclaim unused high-resolution textures under pressure, limit promotions, validate archive response content and preserve previous vegetation on invalid refresh. Three regression fixtures; build and measurements deferred for consolidated validation. [Notes](stability-0804.md).

## 0.80.3 — Consolidated Loading & Runtime Stability

- Reuse parsed OMF across models by resolved asset identity, bound legacy frame allocation before baking, share level chunk parsing and skip optional diagnostic reads during session startup. Harden DDS record integrity and save NPC roster checks. Two added regression fixtures and extended cache test; build and retail validation deferred for consolidated testing. [Notes](stability-0803.md).

## 0.80.2 — Critical Loading Optimization & Animation Cache

- Bounded content-keyed DDS disk/RAM cache, shared OGF geometry and skeletal import, OMF banks parsed once per model, per-model loading progress, paired lightmap sampling and actor config parsing. Three regression fixtures; compilation and retail performance measurement pending. [Validation notes](loading-0802.md).

## 0.80.1 — Loading Performance & Runtime Stability

- One session worker for CPU preparation, one installation mount per new-game load, reusable decoded level roster, explicit Send handoff of startup data, audio/GPU activation on window thread, stage and total timing. Compilation and retail verification pending. [Validation notes](loading-0801.md).

## 0.80.0 — Full Engine Integration, Stability & Native Build Validation (candidate)

- Static integration review and corrections for Lua test scope, independent numbered task conditions, repeated story cloning, binder reconciliation, authored actor ownership and ambiguous inventory grids. Add a synthetic cross-subsystem gate (also a workspace test), explicit pinned toolchain commands, revision/version verification and packaged smoke logs. Compilation and retail testing remain pending. [Validation notes](integration-0800.md).

## 0.79.1 — Surface Footsteps & Audio Stability

- Resolve actor/ground material step pairs from gamemtl.xr, bounded separate step cache, avoid airborne movement on landing, raise decoded menu cache to accommodate longer tracks, and prioritize overdue ambient channels. Three new regression fixtures; compilation and retail validation pending. [Migration notes](physics-sound-0791.md).

## 0.79.0 — Native xrPhysics & xrSound Architecture (materials and ambient scheduling)

- Preserve CFORM material IDs, import validated gamemtl.xr coefficients, apply grounded flotation to kinematic player movement, schedule authored ambient channels independently and improve ranged/menu playback lifecycle. Four regression fixtures; compilation and retail validation pending. [Migration notes](physics-sound-0790.md).

## 0.78.0 — Native Rendering Architecture & Original Graphics Restoration (visibility and materials)

- Lazy portal projection and coalesced sector traversal, conservative behind-eye rejection, tighter full-detail LOD gap bounds, sector-aware optional texture residency, opt-in alpha-coverage mips for static cutouts, normalized packed local light inputs. Six added regression fixtures; compilation and retail validation pending. [Migration notes](render-0780.md).

## 0.77.0 — Native xrUICore & Original Game Interface (geometry foundation)

- Renderer-independent window identity, fitted canvas, static aspect fitting and dialog clipping. Hidden XML controls no longer populate visible geometry tables; scoped lookup rejects ambiguity; commented includes are skipped. Integrate with existing menu/HUD, inventory/trade and PDA drawing. Seven new regression fixtures; compilation and retail validation pending. [Migration notes](ui-0770.md).

## 0.76.0 — Original Quest & Campaign Runtime (info and task foundation)

- Authored info-portion disable lists with atomic updates and restore-safe configuration, selected Lua status functor adapter, explicit pending/nil task alternatives and staged initialization/rewards. Five regression fixtures added; compilation and retail validation pending. [Migration notes](campaign-0760.md).

## 0.75.0 — Native Lua API & Original Script Engine Architecture (namespace and binder foundation)

- Selected namespace loader with recursive lookup/cycle checks, byte-oriented literal dependency scanning, actor binder from authored script_binding, and packet-aware level/alife lookup. Five regression fixtures added; compilation and retail validation pending. [Migration notes](lua-0750.md).

## 0.74.0 — Native A-Life Simulator & Original Smart Terrain Architecture (switching and allocation)

- Authored switch distance/factor from resolved LTX, deterministic switch transitions, separated online collision proxies and offline graph movement, conflict-aware startup terrain/home and job resolution. Six regression fixtures; compilation and retail validation pending. [Migration notes](alife-0740.md).

## 0.73.0 — Native Server Entities & Original Object Factory (foundation)

- Common Rust factory for authored and generated metadata, common spawn class dispatch, transactional supply registration, retired generated NPC IDs and unregister integration, separate runtime inventory ownership in Lua. Four new tests; compilation and retail validation pending. [Migration notes](server-entities-0730.md).

## 0.72.0 — Native CActor & Original Game Initialization (condition and identity foundation)

- Import authored actor condition coefficients, integrate weight-sensitive power and hysteresis into the existing player controller, honor actor inventory capacity and expose canonical/packet actor identity in Lua. Four new regression tests; build and retail validation pending. [Migration notes](actor-0720.md).

## 0.71.0 — Native Character Catalog & Original XML Compatibility

- Shared per-installation Rust catalog for identities, visuals, dialogue lists and authored supplies. Normalize complete comments before character XML includes; recover unique root actor independently of its packet ID. Four regression fixtures added; build and retail validation pending. [Migration notes](characters-0710.md).

## 0.70.1 — Windows compilation hotfix

- Fix both E0308 errors in native trader LTX rule import: convert borrowed section keys to owned `String` keys and explicitly type the map. Retain the existing trade-factor parsing and disabled-rule behavior. Based on [failed Windows validation](https://github.com/roxas458/XRay-Rust/actions/runs/50071590286); retry and tests pending.

## 0.70.0 — Full Engine Integration, Compilation & Retail Gameplay Validation (stabilization candidate)

- Static audit of accumulated changes, with targeted HUD, supply-count and task-plan validation fixes and new regression tests. No new gameplay systems. Windows build and interactive retail validation pending; see [validation gate](validation-0700.md).

## 0.69.0 — Native Original GUI, HUD & Interface Architecture (widget geometry foundation)

- Resolve scoped authored windows, use explicit menu rows where present, correct 16:10 fitting and minimap transforms, remove duplicate PDA tabs, select inventory mode backgrounds, prioritize core textures and handle opaque grayscale font masks. Seven tests added; not run. [UI migration notes](gui-0690.md).

## 0.68.0 — Native Quest System & Original Campaign Runtime (task lifecycle foundation)

- Import supported CoP task condlists and actions, preserve ambiguous/unsupported task metadata without executing it, atomically commit terminal states and static money rewards, resolve exact live NPC targets and guard native task transitions in Lua. Four tests added; not run. [Quest migration notes](quest-0680.md).

## 0.67.0 — Native Inventory, Trading & Object Interactions (authored supplies foundation)

- Import unconditional supply counts, explicit character XML supplies and packet balances; use typed generated item records and merchant-specific pricing, equip replacement and read-only Lua inventory count. Four new tests pending. [Inventory migration notes](inventory-0670.md).

## 0.66.0 — Native Lua Script Binder & Original Game API (lifecycle foundation)

- Import authored NPC script_binding callbacks, attach table-backed Lua instances to canonical registry identities, dispatch reload/reinit/net_spawn/update/net_destroy with bounded scheduling, and audit original xr_conditions/xr_effects module presence. Three binder tests added; not run. [Lua migration notes](lua-0660.md).

## 0.65.0 — Native A-Life Simulator & Smart Terrain Architecture (population foundation)

- Link population to canonical object identities, retain squad origins, match vacant jobs without displacing existing valid assignments, support bounded deterministic squad count ranges, integrate the original level cross table and global graph route queries. Five new tests; not run. [A-Life notes](alife-0650.md).

## 0.64.0 — Native Object Registry, Factory & Spawn Architecture (identity foundation)

- Introduce typed level-local identities and authored attachment validation, use the same parent resolver for inventory import, bind NPCs, expose read-only Lua record lookup and validate restored inventory against the catalog. Five tests added; not run. [Object migration notes](objects-0640.md).

## 0.63.0 — OpenXRay Architecture & Systematic Rust Reimplementation (foundation)

- Map upstream engine modules at a pinned reference revision; extract NPC lifecycle observations and ordered events from the renderer, reuse switch hysteresis, add bounded Lua event delivery and partial level.object_by_id lookup. Five new tests; not run. [Architecture plan](openxray-0630.md).

## 0.62.2 — Original Main Menu & HUD Fidelity (initial correction)

- Accept four-component authored font coordinates, select native font sheets, use glyph alpha masks and authored menu text metrics, correct nested HUD clock positioning and allow bounded longer menu music. Includes the pending 0.62.1 NPC/profile/weather draft. Source changes only; build and tests pending.

## 0.62.0 — Full Engine Audit, Runtime Stability & Compilation Readiness (stabilization)

- Reconcile online/offline movement invariant, reject ambiguous character profiles and squad IDs, clean restored logic state, share immutable info catalog, and correct manual workflow artifact naming. [Validation checklist](audit-0620.md). Source inspection only; compiler and test results pending.

## 0.61.0 — Original Quest Runtime, Lua Conditions & Gameplay Events (initial milestone)

- Authored info declaration catalog, explicit info condition/action aliases, dialogue entry effects, story NPC signals and backward-compatible NPC game timer saves. [Validation notes](quest-0610.md). Source only; tests not run.

## 0.60.0 — Original Story NPC & Skadovsk Gameplay Reconstruction (initial milestone)

- Authored story-to-NPC links, live trader access, mechanic/config metadata, game-time transitions and per-character diagnostics. [Validation notes](alife-0600.md). Source only; tests not run.

## 0.59.0 — Original NPC Behavior, State Manager & Lua Integration (initial milestone)

- Authored stationary states, ordered simple LTX condition branches, named animation catalog and Lua character/state metadata. [Validation notes](alife-0590.md). Source only; tests not run.

## 0.58.0 — Original NPC Spawn, Squad Lifecycle & Smart Terrain Architecture (initial milestone)

- Rank/reputation profile constraints, unused/default candidates, authored member and terrain links, exclusive home resolution, dialogue names and bounded online catch-up. [Validation notes](alife-0580.md). Source only; tests not run.

## 0.57.0 — Original A-Life Architecture & Native NPC Reconstruction (initial milestone)

- Authored NPC identity metadata, non-random exclusion, explicit identity preservation and named model priority. See [validation notes](alife-0570.md). Source only; compilation and retail verification pending.

Archived from the previous README at 0.55.0. Earlier descriptions and commands reflect their respective historical revisions, not current support status. See the [current README](../README.md).

# XRay-Rust

Independent Rust implementation of X-Ray engine components for the S.T.A.L.K.E.R. trilogy.

**0.15.0 — Unified Game Runtime & Full Engine Integration (experimental).**

First target: Call of Pripyat 1.6.02. Windows, Linux, Android and iOS are planned. This is not a playable engine; no retail game assets or upstream source code are bundled; optional native dependencies are fetched by Cargo.

## Workspace

| Crate | Role |
| --- | --- |
| xray-core | Binary reader and LTX parser |
| xray-vfs | Loose gamedata and experimental archive envelope inspection |
| xray-formats | DDS header and generic OGF/OMF chunk inspection |
| xray-upstream | Optional native XRF bindings and CLI bridge |
| xray-resources | Resource manager, bounded cache and LTX includes |
| xray-render | Validated scene data and optional wgpu desktop preview |
| xray-physics | Static collision scene and kinematic player controller |
| xray-game | Entity registry, lifecycle and animation selection |
| xray-alife | Level navigation, graph routes and bounded NPC simulation |
| xray-script | LuaJIT bridge, info portions, task state and dialogue preview |
| xray-rust | CLI and compatibility re-exports |

Existing parser and VFS code has been moved rather than duplicated. LTX supports UTF-8/Windows-1251, inheritance and quoted includes via the resource manager. The optional native-xrf feature links pinned XRF libraries for DB/XDB reads, decompression, fsgame-based mounting, DDS decoding and typed OGF/OMF parsing. APIs reviewed, but not compiled or retail-tested. The base mode still offers loose-file reads and header inspection. An optional desktop model preview now has a wgpu pipeline, depth buffer, orbit camera, texture upload and GPU buffers; not yet compiled or launched.

## Build and test

    cargo +1.100.1 test --workspace
    cargo build --workspace --release
    cargo run -p xray-rust -- --version
    cargo run -p xray-rust -- probe "path/to/game"
    cargo run -p xray-rust -- dds "path/to/texture.dds"
    cargo run -p xray-rust -- ogf "path/to/model.ogf"
    cargo run -p xray-rust -- omf "path/to/motions.omf"

Optional XRF inspection (install XRF Tools separately from its official project):

    cargo run -p xray-rust -- xrf "path/to/xrf-cli" archive-list "path/to/db"
    cargo run -p xray-rust -- xrf "path/to/xrf-cli" dds-info "path/to/texture.dds"

Other read-only operations: archive-info, ogf-info, omf-info. Pass a trusted local executable. No shell is used. XRF output and exit status are forwarded; no external tool is bundled or run automatically.

Tests are authored but not executed in the delivery environment.

## Roadmap

0.5.1: validation workflow and static fixes. Next: finish Windows and retail model validation, then level buffer decoding and world rendering. Later: physics, animation, A-Life, Lua and gameplay. These are goals, not completed functionality.

## Attribution and licenses

[Authors](../AUTHORS.md) · [Third-party notices](../THIRD_PARTY_NOTICES.md) · [Upstream audit](upstream-audit.md) · [MIT](../LICENSE).

This project is not affiliated with GSC Game World. Users provide their own legitimately acquired game resources. MIT applies to original project code only.

## Native library mode (experimental)

    cargo +1.100.1 test --workspace --features native-xrf
    cargo +1.100.1 run --features native-xrf -- resource "path/to/game" "configs/system.ltx" ltx
    cargo +1.100.1 run --features native-xrf -- texture "path/to/game" "textures/example.dds"
    cargo +1.100.1 run --features native-xrf -- db-read "path/to/db" "configs\\system.ltx"

See [integration and validation notes](native-xrf.md). No build or full dependency audit has been executed.

## Desktop model viewer (experimental)

    cargo +1.100.1 run --features viewer -- view-demo
    cargo +1.100.1 run --features viewer,native-xrf -- view-model "C:/Games/STALKER" "meshes/example.ogf"
    cargo +1.100.1 run --features native-xrf -- level-geometry "C:/Games/STALKER" "levels/zaton/level.geom"

Use a real model path from your installation. Arrow keys orbit; W/S zoom; Escape closes. No full world drawing, skinning, animation, original shader emulation or mobile window lifecycle yet. See [viewer notes](render-preview.md).

## Windows x64 validation

See [Actions](https://github.com/roxas458/XRay-Rust/actions/workflows/windows-validation.yml) and [validation checklist](validation-0.5.1.md). The workflow is manual-only (Actions > Windows x64 validation > Run workflow). It runs base and all-feature tests, compiles the release and uploads an experimental artifact on success. A queued workflow does not establish a successful build. Interactive rendering and retail resource tests are separate.

## Retail validation

Previous Windows validation failed at XRF checkout due to long paths. 0.5.2 shortens Cargo/target paths and adds strict asset diagnostics. See [retail validation](validation-0.5.2.md). Use list-models to discover actual OGF paths and check-model to validate geometry and decode referenced DDS before launching view-model. Successful compilation and retail rendering are not yet established.


## World preview (experimental)

    xray-rust.exe check-world "C:/Games/STALKER" zaton
    xray-rust.exe view-world "C:/Games/STALKER" zaton

WASD fly, Space/left Ctrl vertical movement, left Shift fast movement, hold right mouse button and move mouse to look, Esc closes. Static geometry preview only; not a playable level. Read docs/world-preview.md.

## Environmental preview

World commands accept an optional quality preset: low (256 px), medium (512 px) or high (1024 px). Level-scoped XRF material resolution, approximate terrain mask compositing, hemisphere lightmap sampling, alpha testing/blending, water tint and distance fog are experimental. The detail library and planting grid are read for diagnostics only. See [environment preview](environment-preview.md). Windows validation remains manual-only; no 0.7.0 build or retail check has been run.


## Character preview (experimental)

    xray-rust.exe check-physics "C:/Games/STALKER" zaton
    xray-rust.exe play-world "C:/Games/STALKER" zaton low

WASD walk, left Shift sprint, Space jump, left Ctrl crouch, hold right mouse button to look, R reset position, Esc exit. view-world remains a free-camera mode. Physics uses the original level.cform static triangles via XRF and Rapier. Respawn candidates from level.game are tested for standing clearance; these are not the campaign's initial spawn. A bounded fallback survey is used when no candidate works. No NPC, dynamic props, ladder climbing or campaign runtime yet. See [physics notes](physics-preview.md). No build has been run for 0.8.0.

## Object and animation preview (experimental)

    xray-rust.exe check-spawn "C:/Games/STALKER" zaton
    xray-rust.exe play-populated-world "C:/Games/STALKER" zaton low
    xray-rust.exe list-motions "C:/Games/STALKER" "meshes/example.ogf"
    xray-rust.exe view-motion "C:/Games/STALKER" "meshes/example.ogf" auto-walk

Select a real model that contains bones and motion references. The populated preview places a bounded nearby subset of authored visuals; E toggles a nearby heuristic door proxy (hide/show, not hinge animation). Animation playback is a separate model viewer; placed characters do not yet animate in the world. Squads are read but not expanded into runtime NPCs. See [object preview](object-preview.md). No 0.9.0 build or runtime validation has been run.

## A-Life preview (experimental)

    xray-rust.exe check-alife "C:/Games/STALKER" zaton
    xray-rust.exe play-alife "C:/Games/STALKER" zaton low

The optional fourth argument after the command is an existing OGF preview model reference (after quality), used only for agents without a visual field. The reader imports the game graph embedded in all.spawn, level.ai and authored patrols. Simulation is level-local and non-combat. It is not retail A-Life, and the 0.9 populated-object preview remains separate. See [A-Life notes](alife-preview.md). No build has been run for 0.10.0.

## Story preview (experimental)

    xray-rust.exe check-story "C:/Games/STALKER" zaton
    xray-rust.exe check-script "C:/Games/STALKER" xr_logic
    xray-rust.exe check-story-alife "C:/Games/STALKER" zaton

Use the discovered paths with list-dialogs, list-tasks and dialog-preview. The latter is a console conversation, not an in-world NPC UI. Original scripts are syntax-checked only; the engine's full Lua object API and retail quest logic are not implemented. See [story notes](story-preview.md). No build has been run for 0.11.0.

## Inventory preview (experimental)

    xray-rust.exe check-inventory "C:/Games/STALKER" zaton
    xray-rust.exe inventory-preview "C:/Games/STALKER" zaton

Inspect authored items and containers, then test pickup/drop, equipment, storage and preview trading in the console. The observer can visit an authored object for this diagnostic. The Lua API exposes a read-only inventory snapshot and story events on ownership changes. Character movement includes prototype stamina. See [inventory notes](inventory-preview.md). No build has been run for 0.12.0.

    xray-rust.exe play-inventory "C:/Games/STALKER" zaton low

The separate world inventory preview shows a bounded set of nearby ground items. F picks the nearest rendered item within reach, G drops the last picked item, I prints the bag. The window title shows weight, health and stamina. Trading, storage and equipment remain console-only; no retail HUD, item rigid bodies or save persistence yet.

## Audio and environment preview

    xray-rust.exe list-weather "C:/Games/STALKER"
    xray-rust.exe list-sounds "C:/Games/STALKER" step
    xray-rust.exe check-sound "C:/Games/STALKER" <ogg-reference>
    xray-rust.exe play-environment "C:/Games/STALKER" zaton low <cycle> 18

Replace placeholders with discovered retail references. Optional step, interaction and voice OGG references follow the hour (use - to omit one). T advances the clock by an hour, J plays the selected interaction sound, K previews the selected voice. Footsteps use grounded movement distance, ambient sounds use weather references. Separate preview, not full original gameplay or NPC dialogue playback. See [environment and audio notes](audio-weather-preview.md). No build has been run for 0.13.0.

## Unified session preview

    xray-rust.exe list-ui "C:/Games/STALKER"
    xray-rust.exe play-session "C:/Games/STALKER" zaton low <cycle> 18 session.xrsave

Select a real cycle from list-weather. The menu appears after loading level resources; start the session, press I for inventory and Esc for pause, save/load and settings. Optional UI DDS and explicit dialogue XML/id can follow the save path. Russian/English menu text; original string tables where available. See [UI and save notes](ui-save-preview.md). No build has been run for 0.14.0.

## Unified runtime 0.15.0

The play-session mode adds static props and interactive door proxies while excluding duplicate NPC/item visuals. The initial player spawn prefers the original actor record, with clearance-tested fallback. Saves use format 2 (crouch and door state; format 1 is rejected explicitly). The Windows x64 workflow remains manual-only, now with all-target checks and duplicate dependency diagnostics. See [integration audit](runtime-audit.md). No build or original campaign test has been run for this revision.

## 0.15.1 Windows validation

This version adds a synthetic inventory/Lua/save roundtrip smoke command, disk save regression test and build logs. Windows validation runs only by manual dispatch or an explicit edit to .github/windows-build-request.txt. Normal source pushes do not launch builds. The downloadable artifact is produced only after successful compilation and tests. Real Zaton validation requires a local retail installation. See [Windows runtime checklist](windows-runtime-validation.md).

## 0.15.2 — Retail spawn resolution fix

Use the mounted logical path for `all.spawn` in the entity, inventory and A-Life readers. Generic asset-reference resolution does not support Spawn. Adds regression tests and an `XRAY_SPAWN_RESOURCE` diagnostic. Retail session still requires local validation.

## 0.15.3 — Retail Rendering, NPC & Resource Compatibility Fixes

Import explicit startup squads from local simulation.ltx, look up character profile visuals, retry retail XML string tables with literal ampersands repaired, redistribute texture budget across materials, and report unique unresolved audio references. The Windows workflow is manual-only. No compilation or retail test has been run for this revision. See docs/retail-compatibility.md.

## 0.15.4 — Advanced Retail World & NPC Compatibility

Initial detail vegetation preview uses original level.details models and slots, collision-ground placement and bounded mesh/texture budgets. Windows workflow remains manual-only. No compilation or retail test has been run for this revision.

0.15.4 also improves NPC profile matching, interpolates sampled original animations, adds level.env_mod local overrides and shares GPU textures by content hash. See [retail world preview](retail-world-preview.md).

## 0.15.5 — Retail World Validation & Rendering Stability

Restores the material loader after a malformed source edit, retains foliage and sampler improvements, adds check-details and five-second presentation FPS diagnostics. GPU payload estimates include known vertex, index, unique texture and material uniform bytes only, not actual driver memory, render targets or UI. Explicit Windows build request; ordinary source pushes do not trigger CI. See docs/retail-validation-0155.md.

## 0.16.0 — Advanced Retail Rendering & Living World

Terrain textures have priority within the existing budget. Moving grass cache retains decoded detail models, samples nearby grid cells and rebuilds only after horizontal movement; vertex shader bends vegetation. Windows workflow is manual-only. No build or retail FPS verification for this revision.

NPC model slots are reassigned to nearby online agents of the same original model, with up to 24 allocations under existing memory limits. Placed objects are selected from the full level by distance rather than an initial 240 m radius. String-table recovery preserves individually valid entries, and long ambient clips use a compact half-rate cache. Retail results require testing.

0.16.0 also loads authored legacy DXT sky cubemaps from weather keyframes into a camera-relative sky pass, with a solid-color fallback. Baked lightmap occlusion now influences ambient and direct light separately. Dynamic cast shadows are not implemented. See [0.16.0 compatibility notes](living-world-0160.md).

## 0.17.0 — Native Sky, Shadows & Advanced Graphics Pipeline

Weather cubemaps interpolate adjacent keyframes (including midnight); an authored cloud texture layer uses bounded resources and interpolated weather color. Missing sky faces use existing fallback. Manual Windows workflow only; no build has been run.

0.17.0 adds a local 1024-square alpha-tested sun shadow map, GPU rain streaks, foliage wind, approximate water coloration, conservative static-mesh frustum culling and distance-based detail/animation LOD. WGSL parser/validator test added. See [graphics pipeline notes](graphics-0170.md). No build or retail GPU test performed.

## 0.18.0 — Native CoP UI Runtime

Read-only local XML layout, include and texture-atlas interpretation. No original game assets are bundled. Manual Windows workflow only; this source revision requires compilation and visual validation.

The unified session automatically loads supported original UI XML and texture descriptors from the mounted game installation. Supported original menu buttons map to native session operations. HUD uses recognised authored anchors when available. Inventory/dialogue/settings reuse supported background art, with native controls. Missing or unsupported layout elements fall back to the existing native UI. See docs/cop-ui-0180.md. No original UI assets are distributed.

## 0.19.0 — Original CoP Menu, HUD & Interface Fidelity

Grid inventory uses local original atlas cell sizes, with native equipment and drop actions. PDA (P) shows actual recorded task states. Save/load screens preview the current native slot before confirmation. No original campaign save support. Manual Windows workflow only; no compilation performed.

0.19.0 also adds authored bitmap font coordinate parsing, local menu music/click playback, original cursor texture and map image/player position when the original resources resolve. The map is a whole-level preview, not full retail radar. No build or original asset test run.

Original OGM menu backgrounds are detected from authored picture references; an optional explicitly configured local FFmpeg decodes a bounded eight-second loop (384x216, 8 fps). No decoder binary or original media is shipped. Without a decoder or supported media the static/native fallback remains. See docs/cop-ui-0190.md.

## 0.20.0 — Full Retail UI Compatibility & Native Video Runtime

Eight independent preview save slots, difficulty selection UI (no retail difficulty rules yet), inventory reordering and drag to compatible equipment slots, PDA task/map tabs. Manual build only. Source changes are not yet compiled or validated.

0.20.0 integrates an experimental native Theora stream via siglus_omv_decoder, loops at EOF, converts YUV420 to RGBA and uses authored menu texture references. Adds rotating local map, HUD values at recognised anchors, optional authored equipment rectangles and animation metadata. Original UI controllers, exact cursor animation metadata and difficulty gameplay rules remain incomplete. See docs/cop-ui-0200.md. Manual build only.

## 0.20.1 — Full Engine Compilation & Retail UI Validation

Explicit Windows CI validation request. Added all-eight-slot disk roundtrip and synthetic native Theora stream tests (fixture generated when the CI encoder is available), video crop validation and static fallback after playback failure, pointer-position drop detection. CI does not contain retail resources or provide interactive visual validation. Review dependency notices before redistribution.

## 0.20.2 — Retail UI startup hotfix

Theora runs on a dedicated 64 MiB stack worker; Windows MSVC executable reserves a 32 MiB main stack. Legacy XML comments are ignored without editing retail resources. Stage diagnostics pinpoint UI initialization failures. Set XRAY_DISABLE_MENU_VIDEO=1 for static fallback, or XRAY_DISABLE_RETAIL_UI=1 for native controls. The reported retail startup stack overflow is not yet reproduced or confirmed fixed. See docs/startup-0202.md.

## 0.20.3 — Original CoP UI Resource Resolution & Menu Restoration

Expanded texture descriptor formats, mounted DDS resolution, equipment atlas selection, font aliases and authored menu region coordinates. Windows workflow is manual-only. No original assets are bundled; runtime results require a later build and retail test.

0.20.3 also supports independent native menu videos by authored reference, two-file stereo music, fixed/proportional bitmap fonts, centred authored menu captions and additional sound-source discovery. These changes are not compiled or retail-tested. See docs/cop-ui-0203.md.

## 0.21.0 — Advanced Retail UI & Original Game Startup

Menu-first startup loads UI assets and strings without level geometry, collision or A-Life. Selecting new/load game invokes deferred preparation with real stage progress and replaces the temporary menu renderer on the same window. CPU stages run on the event-loop thread for now. Windows workflow remains manual-only. No compilation or retail test performed.

0.21.0 adds retained widget hierarchy and inherited visibility/opacity, authored difficulty page where recognised, bounded SEQ texture sequences, a shared media clock and multiple authored bitmap font metadata entries. See docs/cop-ui-0210.md. Source implementation, not verified fidelity.

## 0.22.0 — Native Campaign Runtime & Original Game Logic

Bounded actor LTX information/timer state machine, imported original task metadata, difficulty profiles and cross-level graph exit discovery. Unknown conditions/effects are not executed. This is a partial campaign runtime, not a playable retail campaign. Windows workflow remains manual-only.

0.22.0 prepares geometry and collision on a dedicated worker and keeps the event loop responsive during that phase. Preserves startup Smart Terrain assignments, adds bounded original dialogue XML include expansion and stricter unsupported actor-rule handling. See docs/campaign-0220.md.

## 0.23.0 — Original Lua Runtime & Campaign Event Integration

Experimental authored space-restrictor volumes, actor zone predicates and named zone events, validated task grants, contextual trusted Lua API, and save-state validation. The original campaign is not yet playable. See [campaign notes](campaign-0230.md). Windows workflow remains manual-only; no compilation or runtime test has been performed.

## 0.24.0 — Native NPC Dialogue, Smart Terrain & Campaign Startup

Experimental exact authored character dialogue bindings, speaker-locked interaction, persistent campaign timers and local story object identity import. Explicit startup Smart Terrain assignments override guessed patrols. See [campaign notes](campaign-0240.md). Manual Windows build only; no compilation or retail test performed.

## 0.25.0 — Persistent Lua Runtime & Full Campaign Initialization

Experimental session-scoped Lua VM, ordered mounted module loading, explicitly selected initializer and native task/zone/story-object/NPC snapshot bindings. The original startup entry is not yet verified; execution is opt-in. See [campaign notes](campaign-0250.md). Windows workflow remains manual-only; no build or retail test run.

## 0.26.0 — Original Script Compatibility & Native Game Object Runtime

Experimental Lua actor/NPC/story-record userdata, bounded literal require discovery, validated task transitions and optional periodic Lua updates. See [campaign notes](campaign-0260.md). No build or original game test performed; manual Windows workflow only.

0.26.0 additionally bridges known XML dialogue preconditions/actions at selection time; unrecognized callbacks remain blocked.

## 0.27.0 — Native Smart Terrain Jobs & Full A-Life Runtime

Experimental exact-name exclusive initial walker job import, deterministic assignment, group roster and online/job-arrival events. See [A-Life notes](alife-0270.md). Manual Windows build only; no compilation or retail test performed.

## 0.28.0 — Advanced NPC Logic Schemes & Dynamic A-Life Simulation

Experimental reachable NPC logic states, simple info/timer transitions, stationary remark projection and optional saved job state. See [A-Life notes](alife-0280.md). Manual Windows build only; no compilation or retail test performed.

## 0.29.0 — Native Object Registry & Advanced NPC Scheme Integration

Indexed Lua NPC registry, offline object lookup and scoped native on_signal transitions from explicit trusted Lua events. See [runtime notes](alife-0290.md). Manual Windows build only; no compilation or retail test performed.

## 0.30.0 — Native Smart Cover, Animation State Manager & NPC Binder

Experimental non-combat smart-cover anchors, exact animpoint navigation projection, named remark OMF clips and real playback-clock anim_end events. See [runtime notes](alife-0300.md). Manual Windows build only; no compilation or retail test performed.

## 0.31.0 — Native Animation Controller & Dynamic Smart Terrain Runtime

Limited CoP idle-state aliases, exclusive non-combat cover reservations, looped animpoint poses and optional named-clip phase saves. See [runtime notes](alife-0310.md). Manual Windows build only; no compilation or retail test performed.

0.31.0 also adds a bounded 0.2-second crossfade using existing sampled vertex poses; not a full skeletal blend controller.

## 0.32.0 — Native Skeletal Animation & Advanced NPC Behavior

Experimental local-space skeletal interpolation, quaternion crossfades, CPU weighted skinning, shared bone-key clips and bounded legacy vertex-frame fallback. See [runtime notes](alife-0320.md). Manual Windows build only; no compilation or retail test performed.

## 0.33.0 — GPU Skeletal Animation & Native Animation Graph (experimental)

NPC compute skinning writes the existing color/shadow vertex buffer from validated bind-space weights and CPU joint palettes. Bounded GPU allocation, optional CPU fallback (`XRAY_DISABLE_GPU_SKINNING=1`), and ordered masked local-pose layer evaluation integrated into crossfades. Far stationary agents use a 10 Hz pose cadence, while moving and newly assigned agents retain the existing cadence. The full retail state graph, animpoint entry/exit clips, background actions and new save fields remain pending. See [runtime notes](alife-0330.md). Windows workflow remains manual-only; no compilation or retail test performed.

## 0.34.0 — Native Animation State Machine & Advanced NPC Life Simulation (experimental)

Bounded looping graph selects available named OMF entry/background variants, preserves the active variant and normalized phase in existing saves, refills vacant exact Smart Terrain jobs, shares immutable GPU skinning rest buffers per model and adds a bounded joint-aim primitive. See [runtime notes](alife-0340.md). No build or retail validation performed; Windows workflow remains manual-only.

## 0.35.0 — Native IK System & Full Animation State Integration (experimental)

Original OGF joint names, bounded standing foot-contact IK and ambient head/spine yaw as a procedural pose layer, local Lua quoted motion reference discovery, and backward-compatible animation cycle saves. See [runtime notes](alife-0350.md). Exit choreography and full Lua animation graph import remain incomplete. Manual Windows build only; no compile or retail test performed.

## 0.36.0 — Advanced IK, Animation Transitions & Native NPC Runtime (experimental)

Resolved animpoint exit clips defer authored state transitions and cover release until playback completion, with optional native exit save rows. Nearby walking NPCs gain conservative contact-gated IK, small pelvis/foot corrections and smoothed ambient look. Validated original OMF partial-partition cycles can override a locomotion base pose. See [runtime notes](alife-0360.md). Windows workflow remains dispatch-only; no compilation or retail test performed.

## 0.37.0 — Native Animation Channels & Advanced Character Simulation (experimental)

Independent partial-pose fade channels, imported OMF blend parameters and marker intervals, additive procedural pose correction, conservative running IK and initial RootMover extraction/cadence adjustment. See [runtime notes](alife-0370.md). Windows workflow remains dispatch-only; no compilation or retail test performed.

## 0.38.0 — Native Root Motion & Full Character Animation Runtime (experimental)

RootMover-derived navigation pace and graph-constrained Rapier capsule sweeps, distance-driven visual cadence, explicit OMF marker signal dispatch, bounded foot locks, partial-channel save/restore and experimental bone-target FX playback. See [runtime notes](alife-0380.md). Windows workflow remains dispatch-only; no compilation or retail test performed.

## 0.39.0 — Native Character Physics & Advanced A-Life Integration (experimental)

Online NPC capsule separation, bounded graph-edge rerouting and sampled RootMover curves synchronized to accepted travel, epoch-checked marker boundaries and improved FX fade handling. See [runtime notes](alife-0390.md). Windows workflow remains dispatch-only; no compilation or retail test performed.

## 0.40.0 — Native Character Controllers & Dynamic Physics Runtime (experimental)

Persistent Rapier capsule query colliders for online NPCs, player/NPC collision queries and bounded vertical ground settling, partial-edge/root-distance saves and root-yaw diagnostics. See [runtime notes](alife-0400.md). Windows workflow remains dispatch-only.

## 0.41.0 — Native Physics Bodies & Character Runtime Stability (experimental)

Kinematic Rapier bodies with attached NPC capsules, bounded vertical sweeps, validated original OGF bone collision metadata and visual root-heading compensation. See [runtime notes](alife-0410.md). Windows workflow remains dispatch-only on main.

## 0.41.1 — Coordinate System Fix & Retail Runtime Stability

Left-handed camera/projection in original world coordinates; aligned movement, sky basis, shadow projection, radar and audio listener. Main menu version follows the crate version. Root-motion selection diagnostics distinguish missing clips, flags, displacement and curve eligibility. See [runtime notes](runtime-0411.md). Manual Windows validation only.

## 0.42.0 — Native Retail Rendering & Lighting Overhaul (experimental)

Original material bump pairs resolved by XRF, linear normal/gloss decoding and derivative tangent shading; bounded normal-map budgets, bilinear vertex lightmap sampling, bounded diffuse mip chains, cached frustum planes light-plane shadow stabilization, and authored clamp/shadowless/self-lit properties. See [runtime notes](render-0420.md). Windows workflow remains dispatch-only.

## 0.43.0 — Native Dynamic Lighting & Advanced Material Runtime (experimental)

Import authored point and spot lights from the compiled level; bounded local-light forward accumulation. See [runtime notes](render-0430.md). Windows workflow remains dispatch-only.

0.43.0 also adds bounded authored detail textures and shared model THM normal maps. Deferred shading and parallax remain pending.

## 0.44.0 — Native Deferred Rendering & Advanced Lighting Pipeline

Opt-in experimental deferred opaque rendering with a bounded G-buffer and shared material/light evaluation. Set XRAY_DEFERRED=1 to request it; Forward Rendering remains the default. See [runtime notes](render-0440.md). Manual Windows validation only.

Optional XRAY_LOCAL_SHADOWS=1 adds one bounded spotlight shadow map to either lighting path.

Optional XRAY_PARALLAX=1 enables declared material height offsets; detail sampling fades with projected footprint.

## 0.45.0 — Native HDR Rendering & Advanced Post-Processing

Optional XRAY_HDR=1 enables deferred opaque HDR lighting, GPU exposure adaptation, quarter-resolution bloom and tone mapping. Forward remains default. See [runtime notes](render-0450.md). Manual Windows validation only.

XRAY_SSAO=1 enables experimental contact occlusion; local spot shadows have stabilized selection and filtered edges. Analytic water/gloss reflection response, not scene reflections.


## 0.46.0 — Native Advanced Shadows & Atmospheric Rendering

Optional `XRAY_CSM=1` enables three nested, texel-snapped directional shadow maps; `XRAY_LOCAL_SHADOWS=1` now supports two ranked spotlights. HDR composition includes sky, water, transparent meshes and rain before tone mapping; UI remains LDR. `XRAY_ATMOSPHERE=1` enables experimental height fog and four-sample shadowed sunlight scattering. See [runtime notes](render-0460.md). Manual Windows validation only; no GPU parity claim.


## 0.47.0 — Native Advanced Reflections & Water Rendering

Authored weather sky cubemaps are reused for material reflections and water; no duplicate cubemap allocation. Optional `XRAY_WET_SURFACES=1` adds time-smoothed rain wetness. `XRAY_SSR=1` and `XRAY_WATER_REFRACTION=1` request the experimental deferred HDR path and a half-resolution opaque scene snapshot. SSR is limited to opaque glossy/wet surfaces; water uses sky reflection and depth-guarded screen refraction. See [runtime notes](render-0470.md). Windows validation remains manual-only.


## 0.48.0 — Native Advanced Materials & Physically Based Lighting

Optional `XRAY_PBR=1` selects GGX/Smith/Schlick direct lighting for sun and local lights with legacy gloss-derived roughness and conservative name-based metallic defaults. `XRAY_WATER_SSR=1` traces water reflections against the shared opaque HDR snapshot. `XRAY_PUDDLES=1` enables procedural wet patches and `XRAY_RAIN_OCCLUSION=1` adds a bounded top-down rain depth pass. See [runtime notes](render-0480.md). Manual Windows validation only.


## 0.49.0 — Native Global Illumination & Advanced Environment Lighting

Optional `XRAY_SSGI=1` adds a bounded 12-sample screen-space diffuse bounce using the existing immutable HDR snapshot. `XRAY_IBL=1` with `XRAY_PBR=1` uses linear-light sky face mip filtering and a generated split-sum BRDF LUT. `XRAY_LIGHT_PROBES=1` blends up to eight authored local ambient volumes at surface positions. `XRAY_SSAO_HIGH=1` enables 16 rotated AO samples. Existing XRF lightmap hemisphere input is retained. See [runtime notes](render-0490.md). Windows validation remains manual-only.

Next development milestone: [0.50.0 — original Call of Pripyat main menu and interface reconstruction](ui-0500-roadmap.md).


## 0.50.0 — Native Call of Pripyat Main Menu & Retail UI Reconstruction

Retail menu now preserves authored page order, per-page button heights/fonts, spacing and moving selector artwork. Main/last-save, pause/death and difficulty pages are selected explicitly. Arrow keys, Enter, Space and mouse selection are supported. Last save uses the most recently modified valid XRay-Rust slot. Unknown or unsupported retail callbacks remain visible but disabled. Existing mounted DDS, OGM, font and menu audio paths are retained with menu asset priority and 4:3 fallback when widescreen XML is absent. See [runtime notes](ui-0500.md). No proprietary game assets bundled. Windows validation remains manual-only.


## 0.51.0 — Native Settings & Save Interface

Settings and save/load windows use mounted retail XML backgrounds, dialog anchors, tab and button artwork where available. Four functional options tabs, independent JSON preferences, Forward/Deferred/HDR selection, window size/fullscreen and 16 experimental render switches. Named XRay-Rust save slots with overwrite confirmation and optional 128x128 pre-UI surface readback thumbnails. Original retail .sav files remain unsupported. See [runtime notes](ui-0510.md). Windows validation remains manual-only.


## 0.52.0 — Native In-Game HUD Reconstruction

Mounted maingame and zone_map layouts, nested hud_states progress textures, bounded circular rotating minimap with authored frame/compass where available, nearby container/trader markers, interaction hints and task notifications. Four session-local quick selection slots resolve owned items and open inventory; direct item consumption is not implemented. See [runtime notes](ui-0520.md). Windows validation remains manual-only.


## 0.53.0 — Native Inventory & Trading Interface

Uses mounted actor menu grid geometry and DDS item icons, available equipment anchors, localized item descriptions, and a nearby holder selector. Buy/sell and container exchanges use existing inventory ownership, capacity, distance and balance checks. Trading is per-item at preview prices, not full retail barter. See [runtime notes](ui-0530.md). Windows validation remains manual-only.


## 0.54.0 — Native PDA & Dialogue Interface

Uses mounted PDA/task/map and talk XML layouts with separate local and global map texture loading, bounded mouse pan and zoom, active task zone markers, journal filtering, and session-local dialogue history. Dialogue choices still use the existing validated story and Lua runtime. See [runtime notes](ui-0540.md). Windows validation remains manual-only.


## 0.55.0 — Full Retail UI Integration & Stability

Integrated UI transition cleanup, task snapshot notifications, legacy animation timing, font and language fallback, aspect-correct 4:3/16:9 canvas fitting, inventory action audio, bounded resource diagnostics, save metadata freshness and safer temporary file replacement. Static integration review only: Windows check/test/build and retail visual validation are still required. See [audit notes](ui-0550.md). Manual Windows validation only.

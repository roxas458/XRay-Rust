# 0.5.1 validation

Static review focused on the renderer, dependency manifests, resource cache, OGF conversion, shader and CLI. It is not a full security audit.

Changes: WGSL struct syntax normalization; GPU initialization validation scope; window-size bounds; fatal OOM exit status; bounded orbit angles; corrected cache reset and zero-cache behavior; early mesh-index checks; texture prefix normalization. Added 5 tests (two cache, three native asset fixtures), taking the authored test count to 54 (feature-dependent).

Rust 1.100.1 is pinned to match XRF. XRF and wgpu are separate dependencies; final compatibility needs actual Cargo resolution/build. Optional dependencies may still be resolved for a lockfile even in base mode.

Windows validation workflow triggers on changes to itself or manually. It resolves and records the graph, runs base and all-feature tests, builds the MSVC x64 executable and runs CLI smoke commands. It uploads diagnostics and, on success, the experimental package. No per-commit continuous builds. Full license/advisory inventory still required before public release.

Interactive GPU and original game validation require a machine with a supported GPU and legitimate local data. CI does not launch a graphical window.

    cargo run --features viewer -- view-demo
    cargo run --features viewer,native-xrf -- view-model "C:/Games/STALKER" "meshes/example.ogf"

Choose an existing model path. Confirm geometry, textures, resize, camera, and exit. Missing textures are explicitly logged. Synthetic fixtures are not original game data. Do not mark the retail validation passed until actually performed.

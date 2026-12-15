# XRay-Rust

Independent Rust implementation of X-Ray engine components for the S.T.A.L.K.E.R. trilogy.

**0.4.0 — Advanced Native Library Integration & Resource Management (experimental).**

First target: Call of Pripyat 1.6.02. Windows, Linux, Android and iOS are planned. This is not a playable engine; no retail game assets or upstream source code are bundled; optional native dependencies are fetched by Cargo.

## Workspace

| Crate | Role |
| --- | --- |
| xray-core | Binary reader and LTX parser |
| xray-vfs | Loose gamedata and experimental archive envelope inspection |
| xray-formats | DDS header and generic OGF/OMF chunk inspection |
| xray-upstream | Optional native XRF bindings and CLI bridge |
| xray-resources | Resource manager, bounded cache and LTX includes |
| xray-rust | CLI and compatibility re-exports |

Existing parser and VFS code has been moved rather than duplicated. LTX supports UTF-8/Windows-1251, inheritance and quoted includes via the resource manager. The optional native-xrf feature links pinned XRF libraries for DB/XDB reads, decompression, fsgame-based mounting, DDS decoding and typed OGF/OMF parsing. APIs reviewed, but not compiled or retail-tested. The base mode still offers loose-file reads and header inspection. No renderer yet.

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

0.4.1: compile and dependency audit, validate original assets. 0.5.0: experimental rendering and world loading. Later: physics, animation, A-Life, Lua and gameplay. These are goals, not completed functionality.

## Attribution and licenses

[Authors](AUTHORS.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Upstream audit](docs/upstream-audit.md) · [MIT](LICENSE).

This project is not affiliated with GSC Game World. Users provide their own legitimately acquired game resources. MIT applies to original project code only.

## Native library mode (experimental)

    cargo +1.100.1 test --workspace --features native-xrf
    cargo +1.100.1 run --features native-xrf -- resource "path/to/game" "configs/system.ltx" ltx
    cargo +1.100.1 run --features native-xrf -- texture "path/to/game" "textures/example.dds"
    cargo +1.100.1 run --features native-xrf -- db-read "path/to/db" "configs\\system.ltx"

See [integration and validation notes](docs/native-xrf.md). No build or full dependency audit has been executed.

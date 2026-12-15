# XRay-Rust

Independent Rust implementation of X-Ray engine components for the S.T.A.L.K.E.R. trilogy.

**0.3.0 — Comprehensive Upstream Integration & Rust Foundation (experimental).**

First target: Call of Pripyat 1.6.02. Windows, Linux, Android and iOS are planned. This is not a playable engine; no retail game assets or upstream source code are bundled.

## Workspace

| Crate | Role |
| --- | --- |
| xray-core | Binary reader and LTX parser |
| xray-vfs | Loose gamedata and experimental archive envelope inspection |
| xray-formats | DDS header and generic OGF/OMF chunk inspection |
| xray-upstream | Optional read-only bridge to user-installed XRF Tools |
| xray-rust | CLI and compatibility re-exports |

Existing parser and VFS code has been moved rather than duplicated. LTX supports UTF-8/Windows-1251 and inheritance; includes and full retail semantics remain incomplete. Native DB/XDB mounting, payload decompression, complete model/motion parsing and texture decoding are not implemented. XRF Tools can separately inspect archives and formats through the adapter; this is not an in-process parser. No renderer yet.

## Build and test

    cargo test --workspace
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

0.4.0: audited native library integration, resource manager and retail fixtures. 0.5.0: experimental rendering and world loading. Later: physics, animation, A-Life, Lua and gameplay. These are goals, not completed functionality.

## Attribution and licenses

[Authors](AUTHORS.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Upstream audit](docs/upstream-audit.md) · [MIT](LICENSE).

This project is not affiliated with GSC Game World. Users provide their own legitimately acquired game resources. MIT applies to original project code only.

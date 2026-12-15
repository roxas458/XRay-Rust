# Native XRF integration — experimental

Pinned upstream: https://github.com/xray-forge/xrf-tools/tree/fdf3e918bf42819250881fe12a6335ae63340d9b.
The native-xrf feature links xrf-archive, xrf-vfs, xrf-dds, xrf-ogf and xrf-omf directly. API calls were checked against this revision's README and source. No source was vendored; original upstream history and attribution remain with XRF.

Direct dependency review:
- xrf-archive uses lzokay (LZO), crc32fast, xrf-lzhuf, serde, walkdir and XRF utility crates.
- xrf-dds uses ddsfile, image, image_dds and XRF support crates; native compiler/SIMD requirements need target validation.
- xrf-vfs mounts installation paths from fsgame.ltx and delegates archive decoding.
- OGF/OMF use XRF geometry, chunk and skeleton types.
- Upstream workspace requires Rust 1.100.1, edition 2024. Its own Cargo patches are not automatically inherited by consumers. Full dependency resolution, license inventory and advisory audit are outstanding.

Use a trusted local installation and trusted assets only. Caller-side byte and pixel limits are not a full sandbox; mount/index and third-party parsing allocations are not bounded by the wrapper. Stable game tree assumed. Explicit DB reads check CRC even for stored entries. Texture output is RGBA8 for one mip, suitable for a later GPU upload; no wgpu device yet. OGF/OMF return upstream typed objects; no render mesh conversion or animation playback yet. Includes handle quoted paths, relative parent steps within the resource root, cycles and depth/size budgets; wildcard includes and full engine dialect semantics are not implemented.

Validation commands (not executed here):

    cargo +1.100.1 test --workspace
    cargo +1.100.1 test --workspace --features native-xrf
    cargo +1.100.1 tree --workspace --features native-xrf
    cargo +1.100.1 metadata --format-version 1 --features native-xrf
    cargo +1.100.1 build --release --features native-xrf

Generate and review Cargo.lock, license inventory (cargo-about), and advisories (cargo-audit) before distributing builds. Dependency resolution may need upstream compatibility fixes; no automatic workflow added. No retail fixtures or native build tested yet.

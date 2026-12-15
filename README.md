# XRay-Rust

**Independent Rust reimplementation of X-Ray engine components for the S.T.A.L.K.E.R. trilogy.**

Version: **0.2.0 — Native Virtual File System & Archive Integration** (experimental foundation).

First compatibility target: Call of Pripyat 1.6.02. Windows and Linux are planned desktop targets; Android and iOS are planned mobile targets. This is not a playable engine and is not affiliated with GSC Game World.

## Implemented

- Dependency-free Rust 2021 library and CLI, with unsafe code forbidden in the library.
- Read-only loose-file gamedata backend, normalized relative paths, canonical containment and bounded reads.
- LTX section inheritance, cycle and missing-parent detection, semicolon comments and UTF-8 / Windows-1251 decoding (UTF-8 preferred if ambiguous).
- Checked little-endian binary reader.
- Experimental archive chunk-envelope inspector; no entry indexing, decompression or archive mounting yet.
- 24 unit tests authored; execution has not been verified.

LTX includes, full X-Ray syntax, full fsgame.ltx alias semantics, case-insensitive filesystem lookup and archive overlays remain unimplemented. Parent merge order is left-to-right, then child values override parents; retail compatibility requires fixtures. VFS is intended for trusted stable local game trees, not as a race-proof sandbox.

## Build and test

Install stable Rust, then run:

    cargo test
    cargo build --release
    cargo run -- --version
    cargo run -- probe "path/to/game"
    cargo run -- ltx "path/to/file.ltx"
    cargo run -- vfs "path/to/game" "configs/system.ltx"
    cargo run -- archive "path/to/archive.db"

See [archive research](docs/archive-research.md) for limitations.

## Roadmap

| Version | Planned milestone |
| --- | --- |
| 0.1.0 | Rust foundation |
| 0.2.0 | Loose-file VFS, LTX, binary reader and archive inspection |
| 0.3.0 | Archive mounting validation and original resource formats |
| 0.4.0 | Experimental 3D rendering |
| 0.5.0 | Level loading |
| 0.6.0 | Physics and character movement |
| 0.7.0 | NPCs, animation and A-Life |
| 0.8.0 | Lua, quests and dialogue |
| 0.9.0 | Runtime integration |
| 1.0.0 Alpha | Experimental campaign boot |

These are goals, not completed features. Game assets must be supplied by the user from a legitimate copy. Only independently authored or appropriately licensed code may be integrated.

## License

MIT for original project code; see [LICENSE](LICENSE). Third-party components and game assets retain their respective licenses.

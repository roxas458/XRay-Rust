# XRay-Rust

**Independent Rust reimplementation of X-Ray engine components for the S.T.A.L.K.E.R. trilogy.**

Version: **0.1.0 — Native Rust Engine Foundation** (experimental)

The first compatibility target is S.T.A.L.K.E.R.: Call of Pripyat 1.6.02. Windows and Linux are planned desktop targets; Android and iOS are planned mobile targets.

This prototype is **not a playable game engine**. It contains a minimal configuration parser and installation layout probe. No original source code or game assets are included. This project is not affiliated with GSC Game World.

## Current functionality

- Dependency-free Rust 2021 crate with a library and command-line executable.
- Minimal UTF-8 LTX parser with section and key/value support.
- Installation layout diagnostics.
- Four unit tests (not yet executed in the delivery environment).

The parser does not yet support includes, inheritance, inline comments, non-UTF-8 encodings or all X-Ray syntax. The probe only reports candidate directory markers, not game version or resource compatibility.

## Build and test

Install stable Rust, then run:

```sh
cargo test
cargo build --release
cargo run -- --version
cargo run -- probe "path/to/game"
cargo run -- ltx "path/to/simple.ltx"
```

## Roadmap

| Version | Planned milestone |
| --- | --- |
| 0.1.0 | Rust foundation |
| 0.2.0 | Checked binary chunk decoding, virtual file system and DB archive research |
| 0.3.0 | Original asset formats |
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

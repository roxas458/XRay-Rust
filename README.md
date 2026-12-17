<div align="center">

# XRay-Rust

**The Zone, rebuilt in Rust.**

Independent reimplementation of the X-Ray engine for S.T.A.L.K.E.R.  
First target: **Call of Pripyat 1.6.02**.

![Version](https://img.shields.io/badge/version-0.56.0-8A9B68?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-native-CE795A?style=flat-square&logo=rust&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-x64-426B87?style=flat-square)
![Status](https://img.shields.io/badge/status-experimental-C3A36D?style=flat-square)
[![License](https://img.shields.io/badge/license-MIT-7C8C77?style=flat-square)](LICENSE)

[Download & builds](https://github.com/roxas458/XRay-Rust/actions/workflows/windows-validation.yml) · [Features](#features) · [Getting started](#getting-started) · [Development history](docs/CHANGELOG.md) · [Русский](README.ru.md)

</div>

---

## About

XRay-Rust is a standalone engine project that recreates the architecture and behavior of X-Ray in Rust. It loads resources from an existing copy of S.T.A.L.K.E.R. rather than redistributing the original game. The long-term goal is to support the original trilogy with a modern, maintainable engine, while retaining the atmosphere and interface of the original games.

The engine has a native experimental game-session startup path: load the original main-menu resources first, select a new game or a saved session, then initialize the world, collision, player, environment and supported gameplay systems. The current development milestone reconstructs the original Call of Pripyat main menu, inventory, HUD, PDA and dialogue windows using mounted XML, DDS textures and other retail resources.

> **Development status — 0.56.0:** 0.55.0 was launched locally on retail CoP 1.6.02, including the menu, settings and Zaton. Missing fonts, map/music resources and visual/runtime shortcomings were observed. 0.55.1–0.56.0 address resource loading, retail-drawn controls, terrain layer rendering, baked lighting, NPC placement/locomotion and conservative spatial index-range culling and authored progressive LOD and experimental portal/HOM visibility, archive streaming and MT_LOD ([0.56.0 notes](docs/validation-0560.md)); it has not yet passed compilation or retail testing. XRay-Rust is not yet a full replacement for the retail executable.

## Features

| Area | Implemented in the experimental code |
| --- | --- |
| Game startup | Menu-first startup, new game/difficulty selection, deferred world initialization and loading progress |
| World & resources | Original DB/XDB archives, LTX/XML, DDS, OGF/OMF, level geometry, textures and authored spawn data |
| Player | Movement, collision, jumping, crouching, sprinting, health and stamina |
| World interaction | Nearby item pickup/drop, equipment, containers, preview trading and native saves |
| NPCs & A-Life | Level navigation, Smart Terrain jobs, local online/offline simulation and supported logic schemes |
| Animation | Skeletal animation, CPU/GPU skinning, blends, partial channels, root motion and initial IK |
| Story & scripting | Supported Lua callbacks, info portions, task state, zones, timers and dialogue conditions |
| Atmosphere & audio | Weather cycles, original sky textures, rain, wind, ambient audio and footsteps |
| Renderer | Native wgpu/WGSL Forward and experimental Deferred/HDR modes, shadows, normal/detail maps, SSAO, SSR, PBR, IBL and initial SSGI |

All entries describe source-level implementations or partial compatibility, not a claim that every original game mechanic is playable.

### Reconstructing the original interface

| Interface | Current implementation |
| --- | --- |
| **Main menu** | Authored button order, original background/media, bitmap fonts, music, difficulty and new/load game routes |
| **Settings** | Video, sound, game and controls tabs, resolution, VSync and 16 experimental graphics switches |
| **HUD** | Health/stamina bars, rotating minimap, compass, interaction hints and task notifications |
| **Inventory** | Original item icons, XML-based grids, equipment, drag & drop, descriptions and quick selection slots |
| **Trade & containers** | Nearby trader/container panels, ownership and capacity checks, individual buy/sell or take/store |
| **PDA & dialogue** | Local and global map textures, pan/zoom, known quest targets, journal filters and dialogue history |
| **Save & load** | Eight independent native save slots, custom names, overwrite confirmation and optional scene thumbnails |

The UI uses resources from the user's installation. Some controls are still native egui fallbacks, and pixel-perfect retail fidelity has not been verified. Quick slots select owned items rather than consuming them directly; original .sav files are not supported.

[UI reconstruction notes](docs/ui-0500.md) · [Inventory](docs/ui-0530.md) · [PDA and dialogue](docs/ui-0540.md) · [Integration audit](docs/ui-0550.md)

## Getting started

### 1. Obtain a build

Open [Windows x64 validation](https://github.com/roxas458/XRay-Rust/actions/workflows/windows-validation.yml) and select a **successful** run for the version you want. Download its experimental Windows x64 artifact and extract it to a writable folder.

The 0.56.0 artifact is available only after that revision successfully compiles and passes CI.

### 2. Provide the original game

A legitimately acquired **S.T.A.L.K.E.R.: Call of Pripyat 1.6.02** installation is required. Keep its original game files and archives intact. The engine is not a standalone distribution of the game.

### 3. Start an experimental session

Open PowerShell in the extracted build folder. Set the actual path to your copy:

```powershell
$Game = "C:\Games\STALKER"
.\xray-rust.exe --version
.\xray-rust.exe probe $Game
.\xray-rust.exe list-weather $Game
```

Choose a cycle printed by the last command, then run:

```powershell
$Cycle = "<weather-cycle-from-list>"
.\xray-rust.exe play-session $Game zaton low $Cycle 18 session.xrsave
```

The session startup code presents the main menu before loading the level. This is the intended launch procedure, not a verified 0.56.0 playthrough. Start with low quality and the default Forward renderer; switch to experimental graphics modes after checking stability.

### Controls

| Key | Action |
| --- | --- |
| W / A / S / D | Move |
| Shift / Ctrl / Space | Sprint / crouch / jump |
| Hold right mouse button | Look around |
| E / F / G | Door interaction / pick up / drop |
| I / P | Inventory / PDA |
| F1–F4 | Select assigned inventory item |
| Esc | Pause / return |

## Build from source

Windows x64 is the primary validation target. Linux, Android and iOS are longer-term goals, not available supported builds.

Requirements: the pinned Rust toolchain from [rust-toolchain.toml](rust-toolchain.toml), Git, and the Windows MSVC C++ build tools/SDK.

```powershell
git clone https://github.com/roxas458/XRay-Rust.git
cd XRay-Rust
rustup target add x86_64-pc-windows-msvc
cargo check --workspace --all-targets --all-features
cargo test --workspace --all-features
cargo build -p xray-rust --release --all-features --target x86_64-pc-windows-msvc
```

The executable is under `target/x86_64-pc-windows-msvc/release/`. GitHub Actions uses a manual-only validation workflow with compilation, tests, smoke checks and ZIP artifacts. See [validation notes](docs/ui-0550.md).

## Architecture

| Layer | Workspace crates |
| --- | --- |
| Resource foundation | `xray-core`, `xray-vfs`, `xray-formats`, `xray-resources`, `xray-upstream` |
| Graphics & sound | `xray-render`, `xray-audio` |
| Gameplay | `xray-game`, `xray-physics`, `xray-alife`, `xray-script` |
| Interface & application | `xray-ui`, `xray-rust` |

Built with Rust, wgpu/WGSL, Rapier, Lua bindings, Kira and egui. The optional native resource integration uses pinned [XRF Tools](https://github.com/xray-forge/xrf-tools) libraries. [OpenXRay](https://github.com/OpenXRay/xray-16) is an architectural reference. The original implementation and third-party components are attributed separately.

## Roadmap

| Milestone | Status |
| --- | --- |
| Core resource and gameplay architecture | Experimental implementation |
| Modern rendering & lighting (0.42–0.49) | Experimental implementation |
| Retail UI reconstruction (0.50–0.55) | Integrated in source |
| Windows 0.55.x compilation & retail testing | Next priority |
| Full campaign compatibility and remaining gameplay mechanics | In development |
| Additional games and platforms | Planned |

[Full historical changelog](docs/CHANGELOG.md)

## License & attribution

The original project code is licensed under [MIT](LICENSE). See [AUTHORS.md](AUTHORS.md), [third-party notices](THIRD_PARTY_NOTICES.md) and [dependency licenses](licenses/). This independent project is not affiliated with GSC Game World. S.T.A.L.K.E.R. and original game content belong to their respective rights holders. No proprietary game assets are bundled.

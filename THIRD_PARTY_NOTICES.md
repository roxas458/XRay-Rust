# External projects and licensing

XRay-Rust's independently authored code is MIT. No upstream source or assets are vendored in 0.4.0. Optional native XRF libraries are fetched by Cargo.

| Project | Source | Status |
| --- | --- | --- |
| OpenXRay | https://github.com/OpenXRay/xray-16/blob/dev/License.txt | MIT covers the team's modifications/new code, not automatically the original GSC code. Reference only pending file-level review. |
| IX-Ray | https://github.com/ixray-team/ixray-1.6-stcop | Custom noncommercial MIT-like terms unless otherwise stated. Reference only. |
| XRF Tools | https://github.com/xray-forge/xrf-tools | MIT at repository level; optional pinned Rust libraries and user-installed CLI. See licenses/XRF-Tools-MIT.txt. |
| XRay Anomaly | https://github.com/fincedev/xray-anomaly/blob/main/License.txt | Repository notice identifies proprietary GSC code and noncommercial redistribution conditions unless otherwise declared. Reference only pending provenance review. |

When distributing third-party code or binaries later, preserve their original notices, licenses, and attribution, including dependencies; document exact revision and file provenance. No license clearance is inferred from repository visibility. Do not copy upstream commit authorship or claim authorship of upstream code.

## Native XRF dependency

Revision: fdf3e918bf42819250881fe12a6335ae63340d9b. Original copyright and MIT text preserved in licenses/XRF-Tools-MIT.txt. Full transitive license inventory must be generated before binary redistribution. See docs/native-xrf.md.

## Renderer dependencies (0.5.0)

Optional Cargo dependencies: wgpu 0.19.4, winit 0.29.15, glam 0.27, pollster 0.3 and bytemuck 1.16, plus xrf-level at the existing pinned XRF revision. No vendoring or upstream commit import. Preserve all applicable licenses and generate a resolved dependency license inventory before distributing binaries.

## Material integration (0.7.0)

Optional xrf-material dependency at the existing pinned XRF Tools revision fdf3e918bf42819250881fe12a6335ae63340d9b. Original upstream license retained; no upstream history or game assets imported. Review resolved transitive licenses before distributing binaries.

## Physics integration (0.8.0)

Rapier3D 0.22.0 (Dimforge and contributors), Apache-2.0, used as a Cargo dependency. Upstream: https://github.com/dimforge/rapier/tree/v0.22.0. Original license text in licenses/Rapier-Apache-2.0.txt. No upstream commit history imported. Review resolved transitive dependencies before binary redistribution.

## Objects and animation (0.9.0)

Optional xrf-spawn, xrf-chunk and xrf-visual dependencies at the existing pinned XRF Tools revision fdf3e918bf42819250881fe12a6335ae63340d9b. The original XRF license and authorship are retained; no upstream history or game assets imported. Transitive dependency review remains required before binary redistribution.

## A-Life integration (0.10.0)

Optional xrf-ltx-project dependency from the existing pinned XRF Tools revision fdf3e918bf42819250881fe12a6335ae63340d9b resolves inherited configuration sections from the mounted game data. Original upstream license and authorship remain intact. No imported upstream history or retail assets.

## Story integration (0.11.0)

mlua 0.9.9 (MIT; https://github.com/mlua-rs/mlua/tree/v0.9.9) with vendored LuaJIT (MIT; https://luajit.org/). Optional xrf-dialog and xrf-xml from the existing pinned XRF revision fdf3e918bf42819250881fe12a6335ae63340d9b. Dependencies are fetched by Cargo, not copied into this repository. Preserve all resolved third-party copyright and license notices before binary redistribution. No upstream commit import or original game scripts/text bundled.

## Audio and weather (0.13.0)

Kira 0.9.6 (Andrew Minnich and contributors; MIT OR Apache-2.0; https://github.com/tesselode/kira/tree/v0.9.6), optional CPAL output and Symphonia OGG/Vorbis decoding. Optional xrf-environment and xrf-engine-target at the existing XRF revision fdf3e918bf42819250881fe12a6335ae63340d9b. Original upstream attribution is retained; no retail audio or configuration files included. Review and include resolved transitive notices before distributing binaries.

## UI and saves (0.14.0)

 egui, egui-winit and egui-wgpu 0.27.2 (MIT OR Apache-2.0; https://github.com/emilk/egui/tree/0.27.2), serde and serde_json (MIT OR Apache-2.0). Cargo dependencies; preserve resolved dependency notices when distributing. No original UI assets or game text included.

## UI XML (0.18.0)

roxmltree 0.20.0 (MIT OR Apache-2.0; https://github.com/RazrFalcon/roxmltree). Used to interpret user-provided original local UI layouts. No retail resources included.

## Experimental native Theora (0.20.0)

Uses the published siglus_omv_decoder 0.1.0 and its theora-rs dependency, see https://github.com/xmoezzz/siglus_rs and https://docs.rs/siglus_omv_decoder/0.1.0/. Upstream workspace declares MPL-2.0; preserve applicable upstream and Xiph notices and audit exact published package license/source availability before binary redistribution. No upstream source files copied into this repository. No original media is included.

## Game material library (0.79.0)

Optional xrf-gamemtl at the already pinned XRF Tools revision fdf3e918bf42819250881fe12a6335ae63340d9b. Preserve the existing XRF copyright/license notice; original game material files are read locally and are not included. Review resolved transitive licenses before redistribution.

## Shared resource runtime (0.99.0)

The independently authored weighted cache and shutdown changes introduce no external dependency or license change. Additional Cargo dependency edges point only to the existing workspace xray-core crate. OpenXRay reference revision and inspected header paths are recorded in docs/integration-0990.md; no upstream implementation or game assets are imported. A complete audit of resolved transitive dependency licenses is still required before binary redistribution.

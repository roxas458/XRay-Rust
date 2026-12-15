# Upstream integration audit — 0.3.0

This is a repository-level preliminary review, not a file-by-file audit.

- OpenXRay: C++ architecture and asset compatibility reference; MIT scope limited to contributors' additions/changes.
- IX-Ray: 1.6 engine compatibility reference, noncommercial license conditions.
- XRF Tools: Rust asset tooling for Call of Pripyat, including DB/XDB, LTX, DDS, OGF and OMF. The documented CLI inspection operations are connected via xray-upstream. Upstream also exposes Rust crates (e.g. xrf-archive, xrf-dds), but their dependency graph and toolchain must be tested before in-process integration.
- XRay Anomaly: its README describes Rust VFS, codecs and runtime crates for Monolith. These are claimed capabilities, not verified compatibility with retail Call of Pripyat. License/provenance review is required for each proposed source import.

References:
- https://github.com/OpenXRay/xray-16/blob/dev/License.txt
- https://github.com/ixray-team/ixray-1.6-stcop/blob/default/doc/README.rus.md
- https://github.com/xray-forge/xrf-tools
- https://github.com/fincedev/xray-anomaly
- https://xray-forge.github.io/xrf-book/tools/cli/archive.html
- https://xray-forge.github.io/xrf-book/tools/cli/dds.html
- https://xray-forge.github.io/xrf-book/tools/cli/ogf.html
- https://xray-forge.github.io/xrf-book/tools/cli/omf.html

Next gate: pin a compatible XRF revision, audit transitive dependencies and per-file licenses, validate native library APIs and retail fixtures, implement typed archive backend. No source imports were approved or performed in this preliminary pass.

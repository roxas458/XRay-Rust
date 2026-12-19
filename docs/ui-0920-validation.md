# 0.92.0 — UI runtime audit and Windows validation

Scope: independently authored, resource-free UI runtime and example; no replacement of game-specific screens or redistribution of game resources.

## Reviewed 0.89–0.91 surfaces

| Area | Finding / change |
| --- | --- |
| XML geometry, focus and modal routing | Preserve bounded parsing and cached geometry. Cancel preedit on focus changes, including hiding/disabling controls. |
| Lists and settings | Preserve keyed choices, row culling, binding validation and visibility batching; route a typed event snapshot at the time of each action. |
| Text input | Scalar-based movement was insufficient for extended grapheme clusters. Use a pinned Unicode segmentation crate, bounded input/committed lengths, grapheme-aware editing, clipboard and separate composition preview. |
| GUI adapter | Add explicit surface ownership, pointer capture outside the rectangle, selection by pointer and focus-loss handling. |
| Image resources | Count texture lookup misses, reuse unchanged revisions and allow hosts to cap new upload bytes/count per frame. Deferred replacements preserve existing textures. |
| Dependency declarations | Keep the existing pinned egui 0.27.2 and roxmltree 0.20.0. Add unicode-segmentation 1.12.0 (MIT OR Apache-2.0). CI resolves the lockfile and records the dependency trees. |

Limitations: IME placement and font coverage depend on the host's platform integration; native IME and bidi shaping need device testing. Cache byte accounting approximates RGBA8 payload sizes, not GPU driver memory. The example uses a synthetic egui context and is not a game executable. Native platform window/input integration and performance have not yet been measured.

## Requested Windows x64 check

The separate UI Runtime workflow runs only on explicit dispatch or changes to this particular release validation document. Ordinary source updates do not trigger it. It runs library regression tests for the UI runtime and typed script events, builds and executes the asset-independent example, and publishes dependency information, test logs and the independent example when available. It does not build the game launcher, distribute assets, or validate game screens. The workflow outcome is authoritative; this static audit does not establish a successful build.

Validation request: 0.92.0.

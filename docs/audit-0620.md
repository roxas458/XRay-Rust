# 0.62.0 — Stabilization and manual validation gate

Feature freeze until a verified Windows x64 build and retail test. Targeted static inspection of the 0.57.0–0.61.0 character/profile importer, squad/terrain mapping, NPC job/state transitions, Lua context, dialogue entry effects, timer save/load, manifests and Windows validation workflow. Not a complete compiler-backed audit of the entire engine.

## Findings and corrections
- 0.58.0 retained subsecond offline movement debt during online entry, contradicting the earlier regression test that limits the first online physics tick. Restore a strict 0.1-second online movement budget; discard unprocessed offline subsecond debt on entry. Game-time logic is separate. Update the conflicting 0.58.0 test to the safe invariant.
- Conflicting specific-character class lists and profile definitions are rejected; duplicate identical definitions remain valid. Build class pools only from surviving records. An explicit alias no longer becomes a wildcard class profile when its visual is missing. Ambiguous authored squad IDs are not regenerated.
- Reset the game-time sampling baseline when reinstalling logic; clear stale active records on restore and exclude records without jobs from timer snapshots.
- Share the immutable info-portion declaration catalog with Lua callback contexts using Arc instead of deep-copying up to 32768 strings on each callback. Other runtime allocation and GPU memory behavior remain unprofiled.
- Derive the manual workflow artifact version from Cargo.toml rather than the old 0.56.7 literal. Keep workflow_dispatch only.
- XRF Tools remains pinned to fdf3e918bf42819250881fe12a6335ae63340d9b; its workspace declares Rust 1.100.1, matching the existing toolchain. No dependency upgrades.

## Manual validation order
1. Run Windows x64 validation manually from GitHub Actions on main at the 0.62.0 commit. Inspect dependency metadata, all-target/all-feature cargo check, base and all-feature tests, release build and smoke checks. Alternatively build locally with the pinned Rust toolchain, Git and MSVC Windows SDK. Do not treat source inspection as passing any of these checks.
2. Download the experimental artifact only from a successful run. Use a fresh writable folder and separately preserve existing native saves.
3. Mount an owned CoP 1.6.02 installation. Run --version, probe and list-weather, then play-session on Zaton with low settings and a listed cycle. Check main menu, new game, navigation, original NPC identities, named jobs, dialogue gates and trade access.
4. Save/reload mid-scheme; check game timer continuation, NPC anchors and dialogue info state. Test an older format-2 save separately: the optional timer field is backward-readable, but changes to imported NPC or holder identities can still invalidate a save.
5. Collect XRAY_CHARACTER_CONFLICTS, XRAY_NPC_CHARACTER_DATA, XRAY_SMART_HOME, XRAY_NPC_SCHEMES, XRAY_STORY_NPC_AUDIT, XRAY_QUEST_CATALOG and error logs. Check frame time and memory on the real device; no measured performance claim is made.

## Remaining blockers
No local Rust/Cargo toolchain, dependency network access or retail installation in the editing environment. No cargo check, compilation, tests or GitHub workflow dispatched. New tests are unexecuted. Full original task manager, Lua callback parity, NPC schedules, repair, economy and cross-level A-Life remain incomplete. Original retail saves are not supported. Stop new feature milestones until manual validation identifies the next concrete defect.

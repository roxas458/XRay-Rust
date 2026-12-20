# 0.96.0 development: character rendering

First integration patch: reject GPU skinning targets lacking storage usage and nonfinite rest positions; fall back to rest position for nonfinite accumulated deformation; clear invalid IK contact state. Existing CPU fallback, OGF/OMF readers, NPC animation graph and shadow vertex path remain intact. Added invalid-contact regression test. No build or test run. Third-person player model, original animation parity and attachment integration remain outstanding. Workspace version unchanged.

## Chase camera integration

F6 toggles a collision-limited third-person camera in player mode. Default first-person behavior is unchanged. The render camera position is used for lighting and visibility; gameplay eye and movement remain authoritative. Camera uses a center ray (not a swept sphere), with eight bounded bisection steps and a 0.15 m clearance. Added regression test. Player body and equipment are not yet instantiated; this is camera integration only. No build or test run.

## Original player body
Resolve the root actor section visual from mounted system LTX, load OGF and original idle/walk/run clips with an 8 MiB animation budget, attach to the scene and update a separate CPU-skinned player visual from physics feet and yaw. Visible in chase mode only; equipment swapping, first-person shadow-only pass, crouch clips and retail validation remain pending. No build or test run.

## Player GPU deformation
Player body now participates in the existing GPU skinning allocator before NPC slots, sharing the 32 MiB cap. CPU fallback remains. Added finite palette validation, bounded animation clock and teleport/invalid-time locomotion regression test. Equipment, crouch/jump clips, IK and first-person shadow-only rendering remain pending. No build or test run.

## First-person actor shadows
Separate actor shadow-only visibility from normal mesh visibility. Continue updating the actor pose in first person, and admit its mesh into the existing shadow candidate path while excluding it from ordinary color draws. No changes to NPC visibility. Other GpuMesh constructors must initialize the new flag. No compilation or retail validation yet.

## Generic skeletal pose validation

Architectural reference reviewed: OpenXRay's `SkeletonCustom.h` (bone instances and model/render transforms) and `SkeletonAnimated.h` (animation tracks and per-bone blending), dev revision `6ed63c076168a0763c57822ff9ed9982554be636`. The following changes are independently authored Rust validation, not a port of its code or gameplay. Upstream license notice was checked; no upstream code or content was imported.

- Reject nonfinite or non-normalized joint data before blending and hierarchy evaluation. Validate both endpoint poses, even for zero/full blend weights.
- Stage masked override layers in bounded stack storage before committing the new pose, so failure cannot leave half-applied animation layers.
- Reject nonfinite products while composing model-space joint matrices or deformation palettes and reject nonfinite inverse bind matrices during rig creation.
- Check external world-pose length before allocating; use bounded interpolation without subtracting opposite large endpoints; preserve the existing CPU skinning rest-position fallback.
- Added eight synthetic regression tests for invalid joint state, interpolation extremes, atomic layer rejection, additive overflow, hierarchy overflow, palette overflow, size mismatches and child-before-parent storage order.

This is generic character-runtime hardening within the 0.96.0 development series. No game-specific wardrobe, UI, inventory, format or content integration in this patch. No dependency, manifest version, workflow or asset changes. No compilation, test execution or performance measurement performed.

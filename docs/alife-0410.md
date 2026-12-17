# 0.41.0 — Native Physics Bodies & Character Runtime Stability (experimental)

- Stable Rapier kinematic rigid bodies with attached capsule colliders for online NPCs. Explicit body-to-collider position propagation, removal on offline/reset. A-Life owns graph translation; this is not a dynamic impulse solver.
- Bounded vertical sweep and ground settling within 0.45 m of the graph anchor, contact queries exclude other character shapes. Existing player/NPC and door checks remain; arbitrary falls and dynamic object pushing not implemented.
- Import original OGF IKDATA box/sphere/cylinder geometry and mass with exact bone order, finite bounded dimensions and orientation checks; skip NoPhysics and invalid shapes. Retain metadata in the rig's memory budget as groundwork for future skeletal physics, not active ragdoll simulation. Original coordinate conversion and joint constraints remain pending.
- Remove authored horizontal root yaw drift from visual locomotion, preserving A-Life heading authority; no full rotational Root Motion navigation.
- Reset stale blocked-edge hints on online transition. Three new tests authored and existing registry test extended. Tests and compilation not yet verified.
- Main Windows workflow remains workflow_dispatch only.

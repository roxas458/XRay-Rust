# 0.41.1 — Coordinate System Fix & Retail Runtime Stability

Retail test 0.41.0 reached session ready and displayed the Zaton level. The tester reported mirrored world orientation. Source audit found original level geometry and CFORM in unreflected engine coordinates, but a right-handed camera and projection. The new camera uses left-handed view/projection with 0..1 clip depth. Movement, sky rays and radar share the matching screen-right convention; directional shadow caster and receiver use the same light matrix. Spatial audio listener heading accounts for its existing reflected Z conversion.

Keep the existing persisted yaw (zero = -Z) and world coordinates, original meshes, UVs, winding, A-Life anchors and Rapier colliders. No migration of old saves and no arbitrary reflection of the rendered frame. Original model orientation, cubemap content and retail lighting still require visual comparison. Four regression tests authored, not run. No Windows workflow dispatched.

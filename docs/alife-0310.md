# 0.31.0 — Native Animation Controller & Dynamic Smart Terrain Runtime

Reference review: IX-Ray state_lib.script, state_mgr_animation_list.script, state_mgr_animation_list_animpoint.script and smart_covers_animpoint_sit_low.script. Uses exact identifiers for a limited default idle variant, no upstream code or assets vendored. XRF Tools remains pinned.

- Map wait/wait_trade/idle to default idle clip, and five base animpoint descriptions to their corresponding idle clip. No guessing missing clips; existing OMF resolution and model budgets apply. These are looping poses, not one-shot anim_end sources. Original item-slot selection, random actions, props, entry/exit clips and full controller remain unimplemented.
- Reserve a named non-combat cover for one active NPC, preserve valid reservations, fill vacancies by job priority and ID. Waiting agents do not start a route to an occupied point; the projection does not guarantee physical separation or handle original cover offsets. No dynamic reassignment of the underlying authored jobs. Static fallback jobs with synthetic cover anchor cannot move without valid state.
- Start a cover pose only after reaching its original AI anchor. Normal locomotion before arrival. Playback state belongs to NPC, not recycled visual slot.
- Save optional npc_animations rows (id, scheme state, exact clip, normalized phase, completion). Validate against saved logic and loaded model before changing world. Restore named playback and requeue pending anim_end for completed one-shots. Old saves omit field. Cover ownership is rebuilt; runtime reservation history is not saved. Ordinary locomotion phase is not persisted.
- Four new source tests; not compiled or run. No full NPC binder, full job lifecycle or original controller. Manual Windows build only.

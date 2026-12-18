# 0.81.8 — Advanced Lua, Quest & World Interaction Stability

- One-shot campaign Lua rejects unknown task IDs and direct terminal writes to native-managed tasks, matching persistent VM authority. Standalone diagnostic execution remains unchanged.
- Task callback errors identify the task and callback. Trigger effects are bounded to 256 per trigger and 4096 per dispatch; rejection preserves story and fired flags.
- Restored NPC anchors rebase incidental patrol targets and discard transient queued signals. No save format change; this is not full NPC state serialization.
- Inventory holder interactions use the existing torso-height occlusion test for containers as well as traders. A single ray is approximate and may reject some authored holders; validate in retail levels.
- Four regression fixtures added. No compilation or tests executed. Full retail Lua API, cross-level simulation and original campaign parity remain incomplete.

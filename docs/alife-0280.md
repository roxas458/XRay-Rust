# 0.28.0 — Advanced NPC Logic Schemes & Dynamic A-Life Simulation

- Based on the existing IX-Ray Smart Terrain LTX reference and local XRF-backed resource reader, not copied source. Only already supported explicit walker-entry jobs are candidates.
- Project reachable walker/camper path states and stationary remark states. Camper is locomotion only, remark is stationary only; no original animation, combat, cover, animpoint or look controller. Exact path lookup; no synthetic points.
- Recognize numbered on_info and on_timer transitions with simple +/- info portions, exact state targets and millisecond timers. Unsupported callbacks, effects, signals, missing paths or states disable the dynamic projection for that job (the earlier static job remains). No general job reassignment.
- Evaluate at approximately 4 Hz, one transition per NPC per update, only change route at an authored graph anchor. Uses native story info. No additional path searches per frame.
- Optional npc_logic save field preserves assigned job name, state and age; validate against current roster and imported schemes before mutating world. Old saves default to initial state. No arbitrary Lua variable serialization.
- Add scheme_changed to the existing native signal and optional Lua NPC callback adapter (including initial activation after session load). This is not a retail binder.
- Five source tests added; not compiled or executed. The diagnostic save constructor now initializes both campaign_timers and npc_logic. Object registration/removal, full group lifecycle, full Lua object compatibility, animpoint and original startup remain pending. Windows workflow remains manual-only.

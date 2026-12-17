# 0.36.0 — Advanced IK, Animation Transitions & Native NPC Runtime

- Resolve bounded exact-name exit probes against local OMF data; only registered loaded clips with validated durations defer an authored transition. A-Life owns exit timing independently of rendering, holds the existing cover and stops navigation until completion. Missing exit clips keep the existing immediate transition path.
- Optional native save rows retain source/target state, exact exit clip and phase. Validate against saved anchors, authored rules and resolved clip before restore. No full retail Lua graph or original animation partitions imported.
- One new transition/save test authored. No build or test run; Windows x64 remains workflow_dispatch only.

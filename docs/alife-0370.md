# 0.37.0 — Native Animation Channels & Advanced Character Simulation (experimental)

- Base locomotion clock runs separately from up to four fading named partial-pose channels. Outgoing clips advance independently and fade according to bounded OMF coefficients. The existing logic requests one new named clip at a time; original channel arbitration, FX and concurrent independent scripted actions are not fully implemented.
- Import flags, power, quantized accrue/falloff and up to 64 valid marker intervals per clip from the same original bank used for decoding. Preview rates and weights are clamped, not a byte-for-byte reproduction of engine blending. Marker entries are diagnostics (XRAY_ANIMATION_MARKS=1), not invented gameplay signals; exact retail marker timing/semantics must be verified.
- Additive local pose delta relative to an explicit reference is used for procedural corrections. Original authored additive/FX semantics remain unimplemented.
- Running IK limited to nearby humanoids within 10 m, near-ground foot contacts, small corrections and reduced weights. No authored stance curves or physical foot locking.
- RootMover clips with one root and valid net horizontal displacement supply nominal speed; locomotion cadence ratio clamped 0.65–1.5. Horizontal root drift removed from the visual pose only. A-Life owns world movement; no root-motion navigation or collisions yet.
- Four new tests authored; not executed. No new dependencies or upstream code/assets copied. Manual Windows x64 workflow retained.

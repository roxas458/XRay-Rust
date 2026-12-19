# 0.95.0 development — deferred visual fidelity

Initial source patch: exposure-relative bloom with outlier weighting, shared bounded tone mapping for FXAA and standard output, bounded SSGI metallic response and rejection of invalid snapshot depth, wetness interpolation bounds and gradual SSR receiver distance fade. No additional render targets or texture samples. Existing material and pass bindings retained. This is an independent approximation, not verified X-Ray shader parity. WGSL compilation, tests and retail screenshots pending. Workspace version remains 0.94.0 until integration.

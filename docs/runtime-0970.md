# 0.97.0 — Unified Engine Clock & Simulation Lifecycle

## Architectural reference and scope

Reviewed the timer/pause abstractions in OpenXRay's [FTimer.h](https://github.com/OpenXRay/xray-16/blob/6ed63c076168a0763c57822ff9ed9982554be636/src/xrCore/FTimer.h) and device time/frame declarations in [device.h](https://github.com/OpenXRay/xray-16/blob/6ed63c076168a0763c57822ff9ed9982554be636/src/xrEngine/device.h). This review is about separating timekeeping, update lifecycle and measurement. The Rust implementation is independent; no upstream code, gameplay algorithms or assets are copied. Source visibility is not evidence of unrestricted licensing.

## Implementation

- `xray-core::time::FrameClock`: monotonic, injectable timestamps; separate real-frame limits; zero elapsed time on the first sample following suspension; protection against backwards timestamps; cumulative accepted-sample, clamped-sample, dropped-time and regression counters.
- `xray-core::time::FixedStepClock`: generic rate and bounded per-update step budget with fractional tick accumulation in f64. Finite, nonnegative updates only. Discard excess real-time backlog instead of attempting unlimited catch-up. Track dropped time and interpolation phase. No heap allocation or external dependencies.
- `xray-physics::Session`: existing 60 Hz simulation and at most six fixed steps per advance. Use the same scheduling type instead of a private f32 accumulator. Preserve the existing f32 public advance method and add a precise f64 advance method. Consume a queued jump edge at the first scheduled tick; pause discards queued input and fractional time. Reset and successful restore start a new clock timeline without changing the existing saved payload format.
- `xray-render`: integrate the reusable frame clock for the active simulation (100 ms cap) and visual wetness time (250 ms cap). Inactive windows, UI suspension and focus loss interrupt both clocks. Pause/resume paths clear transient held input and pending physics edges. Existing presentation remains available while simulation is inactive.
- Runtime console diagnostics: `XRAY_FRAME_CLOCK` and `XRAY_FIXED_CLOCK` show cumulative counts and discarded time. The frame and physics dropped-time counters describe distinct stages; they are not a benchmark.
- Retain wgpu, Rapier3D, XRF Tools and LuaJIT dependencies; only internal crate dependencies added. No original C++ library required by these changes.

## Technical limits

This is a common timing foundation, not a full engine rewrite or a gameplay-equivalence claim. The movement constants, collision algorithms, asset loaders and gameplay simulation logic were not replaced. Other existing systems still receive bounded variable frame deltas rather than the fixed-step tick stream. The interpolation value is diagnostic and not yet applied to render interpolation. The existing surface error handling remains; complete device recreation is out of scope. The fixed scheduler prioritizes bounded workload over wall-clock catch-up during long stalls.

## Verification

- 11 unit tests authored for clock configuration, active/paused intervals, backwards timestamps, exact ticks, fractional partitioning, clamping, huge and invalid deltas, timeline discontinuities and alternate rates.
- 5 physics-session tests authored using synthetic floor geometry: fractional input edge consumption, pause cancellation, bounded stall handling, invalid input and successful restore/reset timing.
- Manual validation pending: compile the workspace with existing features, execute the regression suite, and exercise an independently authored synthetic scene at multiple frame rates, after a long frame, focus loss and repeated pause/resume. Compare the console counters with expected fixed-step budgets; inspect CPU timing and potential visual jitter.
- No build, test execution or performance measurements performed. Ordinary development pushes must not launch Windows builds. The earlier workflow definitions remain unchanged.

# R1: finite interpolation output budget

Follow-up to the independent presentation review's sole R1. This is a scoped
third commit on top of `e6bbf16939bd5696d1adab42e1ced8d4239e8044`.

## Contract

`presentation::history::MAX_TEMPERATURE_PLOT_SAMPLES` is **16,384 total samples**,
including real observations and virtual interpolation points. This is an explicit
engineering ceiling, not a PLAN acceptance/performance measurement or a measured
legacy TS limit. With the current 64-bit sample layout it bounds the output to
about 384 KiB, plus bounded auxiliary slopes; the default 18 observations and
four virtual points per segment produce only 86 samples. No claim about measured
frame latency or other hardware follows from this ceiling.

The checked multiplication/addition still report `SampleCountOverflow`. A finite,
representable total greater than the budget returns the new explicit
`PlotSampleError::SampleBudgetExceeded` through the existing Result channel.
The check precedes output reserve, slope allocation and interpolation. Real
observations count against the same budget even with zero virtual points. There
is no truncation, partial successful result, parameter clamping or algorithm
change for accepted inputs. Infinite/NaN/empty/singleton behavior and the default
remain as before.

The review's billion-virtual-point input was **not executed** in JS or Rust.
Static control flow now rejects its computed total before any output allocation;
non-destructive tests exercise the same finite budget-rejection branch using
16,384 virtual points with just two real observations.

## Tests actually run

`presentation-budget-validation.log` records exact commands and fresh output:

- Two new tests pass: finite non-overflowing over-budget rejection; checked
  multiplication and f64 representability overflow; exact 16,384 accepted and
  16,385 rejected using virtual points; exact-boundary all-real input preserved
  and one-extra-real-point rejected; default 18/four yields 86 samples.
- The original two fixture tests pass independently: 94/134 and 57/105, totaling
  151 inputs / 239 actual legacy calls with unchanged exact comparisons.
- Scoped `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass.
- All cargo validation uses `--offline --locked` and the isolated checkout's
  target. No dependency/manifest/lock change; no full matrix or GUI smoke rerun.

## Scope and remaining work

Only history implementation, its tests, and this R1 evidence/log changed.
No main-worktree, other-lane, preference/service/resource or legacy TS edits.
PM still owns fresh review and integration of the third commit after the first
two presentation commits. The error enum has one new variant, so any external
exhaustive matches added in other lanes must handle it when integrating. The
public budget is accessible through the existing public history module; no
additional lib/export/manifest merge seam is introduced.

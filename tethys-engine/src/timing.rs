//! Wall-time lines for the creation-time ledger (`.planning/CREATION-TIME.md`,
//! plan 02.7-05 checks): with the environment variable `TETHYS_STAGE_TIMES`
//! set, each timed stage of world creation prints `stage time: <label> <s> s`
//! to stderr. Reports only: no output byte depends on it, and nothing is
//! printed when the variable is unset.

use std::time::Instant;

/// Whether stage times are printed.
pub fn on() -> bool {
    std::env::var_os("TETHYS_STAGE_TIMES").is_some()
}

/// Wall-clock for these stderr lines only; never read inside a stage (as
/// `pipeline`'s stage timings, ENG-04).
#[allow(clippy::disallowed_methods)]
pub fn now() -> Instant {
    Instant::now()
}

/// Prints the wall time since `started` under `label` when [`on`].
pub fn lap(label: &str, started: Instant) {
    if on() {
        eprintln!(
            "stage time: {label} {:.2} s",
            started.elapsed().as_secs_f64()
        );
    }
}

//! Work split across threads in a way that never changes a result: every
//! helper hands each thread a contiguous range of independent items (rows,
//! columns or lines) and joins the outputs in item order, so the bytes are the
//! same for any thread count. Float reductions stay with the caller, in a
//! fixed order.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

static THREADS: AtomicUsize = AtomicUsize::new(1);

/// Sets how many threads the engine's row-parallel work may use (at least 1).
/// Output does not depend on it.
pub fn set_threads(count: usize) {
    THREADS.store(count.max(1), Ordering::Relaxed);
}

/// The thread count set by [`set_threads`] (1 by default).
pub fn threads() -> usize {
    THREADS.load(Ordering::Relaxed)
}

/// `f` over consecutive ranges covering `0..count`, one per thread, with the
/// outputs concatenated in range order: the same as `f(0..count)` whenever
/// `f` treats every item on its own.
pub(crate) fn map_ranges<T: Send>(
    count: usize,
    f: impl Fn(Range<usize>) -> Vec<T> + Sync,
) -> Vec<T> {
    let workers = threads().min(count.max(1));
    if workers <= 1 {
        return f(0..count);
    }
    let chunk = count.div_ceil(workers);
    let ranges: Vec<Range<usize>> = (0..workers)
        .map(|w| (w * chunk).min(count)..((w + 1) * chunk).min(count))
        .collect();
    std::thread::scope(|scope| {
        let f = &f;
        let handles: Vec<_> = ranges
            .into_iter()
            .map(|range| scope.spawn(move || f(range)))
            .collect();
        let mut out = Vec::with_capacity(count);
        for handle in handles {
            out.extend(handle.join().expect("a worker thread panicked"));
        }
        out
    })
}

/// Fills `out`, which holds runs of `len` values, run by run: `fill(scratch,
/// k, run)` writes run k, with one `scratch` from `init` per thread. Each run
/// is written by exactly one call, so the result is the same as filling the
/// runs in order on one thread whenever `fill` treats every run on its own.
pub(crate) fn fill_runs<T: Send, S>(
    out: &mut [T],
    len: usize,
    init: impl Fn() -> S + Sync,
    fill: impl Fn(&mut S, usize, &mut [T]) + Sync,
) {
    let runs = out.len() / len.max(1);
    let workers = threads().min(runs.max(1));
    let per = runs.div_ceil(workers.max(1)).max(1);
    if workers <= 1 {
        let mut scratch = init();
        for (k, run) in out.chunks_mut(len.max(1)).enumerate() {
            fill(&mut scratch, k, run);
        }
        return;
    }
    std::thread::scope(|scope| {
        let (init, fill) = (&init, &fill);
        for (w, part) in out.chunks_mut(per * len).enumerate() {
            scope.spawn(move || {
                let mut scratch = init();
                for (k, run) in part.chunks_mut(len).enumerate() {
                    fill(&mut scratch, w * per + k, run);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_join_in_order_for_any_thread_count() {
        let square = |r: Range<usize>| r.map(|i| i * i).collect::<Vec<_>>();
        let one = map_ranges(37, square);
        set_threads(8);
        let many = map_ranges(37, square);
        set_threads(1);
        assert_eq!(one, many);
        assert_eq!(one, (0..37).map(|i| i * i).collect::<Vec<_>>());
    }

    #[test]
    fn runs_fill_the_same_for_any_thread_count() {
        let run = |_: &mut (), k: usize, out: &mut [usize]| {
            for (i, v) in out.iter_mut().enumerate() {
                *v = k * 100 + i;
            }
        };
        let mut one = vec![0; 7 * 13];
        fill_runs(&mut one, 7, || (), run);
        set_threads(5);
        let mut many = vec![0; 7 * 13];
        fill_runs(&mut many, 7, || (), run);
        set_threads(1);
        assert_eq!(one, many);
        assert_eq!(one[7 * 12 + 6], 1206);
    }
}

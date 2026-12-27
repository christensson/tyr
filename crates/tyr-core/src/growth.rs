//! How much longer a piece of code takes for more data, for the tests that fail when a
//! step compares everything with everything. It takes the time, best of several runs; where
//! the work can be counted (allocations, [`crate::alloc_count`]; the steps of a loop,
//! [`steps`]), count it instead: a count does not depend on the machine's load.

thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts a step on this thread: called, in tests only, by a loop that must not grow with
/// the square of its data.
pub(crate) fn step() {
    STEPS.with(|n| n.set(n.get() + 1));
}

/// `f`'s result and the steps it counted on this thread.
pub(crate) fn steps<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = STEPS.with(|n| n.get());
    let out = f();
    (out, STEPS.with(|n| n.get()) - before)
}

/// The bound on [`growth`] for 16 times as much: linear is 16, quadratic 256, and 64
/// lies midway between them (their geometric mean), clear of both load and a
/// quadratic regression.
pub(crate) const LIMIT: f64 = 64.0;

/// The best times of a small and a large run, shown with their ratio.
pub(crate) struct Growth(std::time::Duration, std::time::Duration);

impl Growth {
    /// How many times longer the large run took.
    pub(crate) fn ratio(&self) -> f64 {
        self.1.as_secs_f64() / self.0.as_secs_f64()
    }
}

impl std::fmt::Display for Growth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} and {:?}: {:.1}", self.0, self.1, self.ratio())
    }
}

/// How long `small` and `large` take, best of nine each, taken in turn so that a burst
/// of load elsewhere slows both alike; nine, as a burst more often catches the longer
/// run.
pub(crate) fn growth(mut small: impl FnMut(), mut large: impl FnMut()) -> Growth {
    let time = |f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        f();
        t.elapsed()
    };
    let (mut s, mut l) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..9 {
        s = s.min(time(&mut small));
        l = l.min(time(&mut large));
    }
    Growth(s, l)
}

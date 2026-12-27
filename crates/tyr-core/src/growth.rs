//! How much longer a piece of code takes for more data, for the tests that fail when a
//! step compares everything with everything. It takes the time, best of several runs; where
//! the work can be counted (allocations, [`crate::alloc_count`]; the lines a history reads),
//! count it instead: a count does not depend on the machine's load.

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

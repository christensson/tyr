//! How much more work a piece of code does for more data, for the tests that fail when a
//! step compares everything with everything. The work is counted, never timed: its
//! allocations ([`crate::alloc_count`]) and the steps that the loops and lookups at risk
//! count themselves ([`step`]), so that a loaded machine changes nothing.

thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts a step on this thread: called, in tests only, by a loop that must not grow with
/// the square of its data.
pub(crate) fn step() {
    step_by(1);
}

/// Counts `n` steps: the bytes a search or a copy goes over.
pub(crate) fn step_by(n: usize) {
    STEPS.with(|s| s.set(s.get() + n as u64));
}

/// `f`'s result and the steps it counted on this thread.
pub(crate) fn steps<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = STEPS.with(|n| n.get());
    let out = f();
    (out, STEPS.with(|n| n.get()) - before)
}

/// The bound on [`growth`] for 16 times as much: linear is 16, a bisection each a little
/// more, quadratic 256, and 64 lies midway between them (their geometric mean).
pub(crate) const LIMIT: f64 = 64.0;

/// The steps and the allocations of a small and a large run, shown with their ratios.
pub(crate) struct Growth {
    steps: [u64; 2],
    allocations: [u64; 2],
}

impl Growth {
    /// How many times the work of the small run the large one did, in steps or in
    /// allocations, whichever grew more.
    pub(crate) fn ratio(&self) -> f64 {
        let of = |[s, l]: [u64; 2]| l as f64 / s.max(1) as f64;
        of(self.steps).max(of(self.allocations))
    }
}

impl std::fmt::Display for Growth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ([s, l], [a, b]) = (self.steps, self.allocations);
        write!(
            f,
            "{s} and {l} steps, {a} and {b} allocations: {:.1}",
            self.ratio()
        )
    }
}

/// The work of `small`, which handles `n` things, and of `large`. Each of the `n` must count
/// a step at least, so that a run whose only counted loop was written anew without its count
/// fails. Where several loops count, one that stopped counting is not noticed: such a loop
/// needs a test of its own.
pub(crate) fn growth(n: u64, small: impl FnOnce(), large: impl FnOnce()) -> Growth {
    fn work(f: impl FnOnce()) -> (u64, u64) {
        let (((), allocations), steps) = steps(|| crate::alloc_count::allocations(f));
        (steps, allocations)
    }
    let ((s, a), (l, b)) = (work(small), work(large));
    assert!(
        s >= n,
        "{s} steps counted for {n}: does the code still count them?"
    );
    Growth {
        steps: [s, l],
        allocations: [a, b],
    }
}

/// A project under `top` that lists `others` projects beside the product `demo/p0`, each with `n`
/// items `P0-0`, … of type `req` with the id [`id_in`]; its own `model` below what lists them,
/// and `text` in `m.md`.
pub(crate) fn with_projects(
    top: &std::path::Path,
    (n, others): (usize, usize),
    model: &str,
    text: &str,
) -> crate::api::Workspace {
    let top = top.join(n.to_string());
    let write = |dir: &str, model: String, name: &str, text: &str| {
        std::fs::create_dir_all(top.join(dir)).unwrap();
        std::fs::write(top.join(dir).join("tyr-model.yaml"), model).unwrap();
        std::fs::write(top.join(dir).join(name), text).unwrap();
    };
    let files = "files:\n  - {name: markdown, tags: hidden}\n";
    let mut externals = String::new();
    for k in 0..=others {
        let items: String = (0..n)
            .map(|i| {
                let id = id_in(k, i);
                format!(
                    "<tyr-item id=\"{id}\" type=\"req\" key=\"P{k}-{i}\">\nR{i}\n</tyr-item>\n\n"
                )
            })
            .collect();
        let fields = "    fields:\n      - {name: key, type: string, unique: true}\n      - {name: status, type: string}\n";
        let model = format!("id: demo/p{k}\n{files}items:\n  - name: req\n{fields}");
        write(&format!("p{k}"), model, "r.md", &items);
        externals += &format!("  - {{id: demo/p{k}, path: ../p{k}, readonly: true}}\n");
    }
    let model = format!("id: demo/main\n{files}externals:\n{externals}{model}");
    write("main", model, "m.md", text);
    crate::api::Workspace::open(&top.join("main"), crate::api::Access::ReadOnly).unwrap()
}

/// The id of item `n` of project `k` in [`with_projects`].
pub(crate) fn id_in(k: usize, n: usize) -> String {
    format!("{k:04x}{n:04x}-0000-4000-8000-0000000000d1")
}

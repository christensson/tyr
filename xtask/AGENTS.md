# xtask: notes for coding agents

The build tasks (`cargo xtask …`), CI and releases. The root's `AGENTS.md` comes first: principles,
what every change needs, common pitfalls.

## Map
- `src` (a workspace of its own): `web`, `verify` (`verify/growth.rs`: by how much the app grew since
  main), `bench locks` (`bench.rs`),
  `bench linked N` (`bench/linked.rs`: a product and N projects using it in one server),
  `release-check` (`release.rs`; its tests are items, run by CI and `verify`),
  `test-events` (`events.rs`: a lane's `cargo test` kept, then events per test item, the
  fn below it; verify's step "test events"; ADR 0045).
- `.github/workflows/`: `ci.yml` (on Linux also most of what `xtask verify --web --full`
  runs, `tyr check --strict --unscanned` and coverage included; `cargo deny` with
  `deny.toml`; every test lane through `xtask test-events run`, and the `evidence` job,
  the gate on tyr's own results, kept 90 days; ADR 0045);
  `build.yml` builds the four targets' archives from one commit for `dev-release.yml`
  (after CI passes on main, or by hand; replaces the `dev` pre-release, README
  "Development builds") and `release.yml` (a signed tag `vX.Y.Z`: release-check, build,
  every test without the front ends, `tyr self-test` per target, CI's events of the commit judged, publish; by hand a dry
  run; ADR 0043).

## Pitfalls
- `verify`: without `--full` it leaves out, and names, the compiling steps that no file changed
  since `main` is built into (`xtask/src/verify/changed.rs`). Without default features it leaves
  out, with `--full` too, the tests that the default lane ran and that end the same: those of the
  CLI that `verify/slim.rs` finds (CI runs them) and the libraries', which have no features
  (release.yml's `every-test` runs them). `--all` leaves out nothing.
- `verify --web --full` holds the app's **merge build** (`xtask web --merge`, profile `merge`:
  fat LTO in 16 units, a third of the time, about 1 % larger) to the release build's budgets.
  CI, releases and `cargo xtask web` make the release build, and so does `--web --full --all`,
  which is what to run before a release. Sizes are kept and compared per build
  (`verify/growth.rs`).
- "test events" takes the self-test's events that `self_test_passes_on_this_binary` keeps in
  `target/verify/` (`TYR_TEST_KEEP_SELF_TEST`), and says so; without them it runs the self-test.
- Web: `cargo xtask web` builds `crates/tyr-web` into `crates/tyr-server/assets/`
  (git keeps only the folder), which build.rs embeds: rebuild tyr after it. `verify --web`
  leaves the larger `--quick` build embedded, with `--full` the `--merge` build: run `cargo xtask web` before a release build of
  tyr.
  Without assets a placeholder page is served (`TYR_REQUIRE_WEB=1` fails the build
  instead).
- CI builds tyr-server without the web app; locally `assets/` usually holds one, so a
  plain `verify` never lints the code build.rs generates for the placeholder.
  `TYR_NO_WEB=1` builds the placeholder anyway (`verify --full`'s pinned clippy sets it);
  with `TYR_REQUIRE_WEB=1` too the build is refused.
- The wasm budgets, and the Rust and wasm-opt they are measured with: `crates/tyr-web/AGENTS.md`,
  Pitfalls.

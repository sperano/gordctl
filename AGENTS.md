# AGENTS.md

## Repository purpose

`gordctl`, a terminal client (Rust, ratatui) of Gordon's web API on
its token listener (sperano/gordon: `DEPLOYMENT.md`, "API tokens (native
clients)"). `README.md` has its usage and keys.

## Development workflow

- Run before every commit (`.github/workflows/test.yml` runs the same):

  ```sh
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  ```

- Tests sit in a sibling `_test.rs` file (`foo.rs` -> `foo_test.rs`,
  included with `#[path]`), never inline. Shared fixtures are in
  `src/fixtures.rs`.
- Tests use an in-process fake server (`wiremock`), never a live Gordon,
  no real clock, sleep or randomness in an assertion: the stream loop
  takes an injected wait (`stream::follow_with`).
- The smallest terminal laid out for is `ui::MIN_WIDTH` by
  `ui::MIN_HEIGHT` (120x30): the owner's terminals are larger than
  80x24, so no short names or layout fallbacks to fit 80x24.
- No I/O in `src/app`: keys and answers go to `App`, which returns the
  `Effect`s `runtime::Executor` runs.

## Gordon's schema

- `schema/*.graphqls` is a copy of sperano/gordon's
  `internal/graph/*.graphqls` at the commit in `schema/VERSION`;
  `api::ops` tests validate every operation (`ops::documents()`) against
  it. To refresh it, copy the files from that repository's `main` and
  write its commit to `VERSION`; an operation that no longer validates is
  fixed in the same change.
- Gordon also bounds each query's complexity (`MaxComplexity` in its
  `internal/webapi`); this repository cannot check that. Keep new list
  fields within what the web app reads (`web/src/lib/*.ts` there).
- `testdata/lucarne/` holds a golden Lucarne transcript copied from
  Gordon's `web/src/run/dev/goldens`.
- Enums from the schema stay strings: a value a newer Gordon adds is
  shown, not refused.

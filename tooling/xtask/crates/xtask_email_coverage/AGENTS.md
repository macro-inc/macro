# xtask_email_coverage

`cargo x email-coverage`: `list` reads every backend email entry point from
source into `crates/testing/email_e2e/coverage/entrypoints.tsv` (where each kind is
looked for: `coverage/sources.toml`); `report` joins the scenarios'
`evidence.json` and nextest's `junit.xml` with the ledger, whose files
[email_e2e](../../../../crates/testing/email_e2e/AGENTS.md) explains (Coverage).

## Checks

- `cargo x email-coverage list --check` passes when the checked-in list is
  current. After changing an email route, resolver, message type or tool: run
  `list`, commit the file, and map the entry point in `coverage/functions.toml`.
- `just email-e2e-coverage` after a local `just email-e2e`; `--enforce` shows
  what CI fails on.

## Gotchas

- Never skip what cannot be resolved: return an error naming `file:line`. A
  silently missing row makes coverage look better than it is.
- The router walker handles `let` bindings and one final expression; routes
  added in an `if`, by reassignment or through `&mut` are an error by design.
- A hand-listed `[[elsewhere]]` route must be registered in its file as
  `.route("<end of path>", <method>(..))`; comments and attributes don't count.
- A resolver's SDL type comes from code or a `[[graphql_type]]` mapping, never
  from a same-named field elsewhere; export `static_assets/schema.graphql`
  first for a new resolver.
- `list --check` ignores line numbers in `source`; `list` refreshes them.
- A new kind: `Kind` in `src/row.rs`, `src/sources.rs` and `sources.toml`,
  `src/list/<kind>.rs` called in `generate_from`, then `Scenario::hits` in
  `src/report/seen.rs`.
- The report needs a complete `junit.xml` (it matches `NEXTEST_RUN_ID`); a
  retried pass counts but is listed as flaky.
- Ledger contradictions (an unmapped entry point, a function with no entry, an
  unknown name, an `#[ignore]` without `known bug: <id>`) always fail; coverage
  gaps fail only with `--enforce`, which CI uses.
- Only **proved** is covered: performed, checked in `checks.tsv`, and a product
  break in `proofs.tsv` made it fail on that provider; otherwise **claimed**.
  Deferred, owned and dead code are not waived. A `bug = "<id>"` keeps a
  function open and its evidence unread.
- `--known-bugs <dir>` judges known-bug scenarios that pass; a directory
  without `junit.xml` fails, so update the job list in `email_e2e_coverage.sh`
  when a job runs out of such scenarios.

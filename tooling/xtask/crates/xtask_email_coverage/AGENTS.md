# xtask_email_coverage

## What it is

`cargo x email-coverage`, the email end-to-end coverage measurement.

- `list` reads every backend email entry point (routes, webhooks, GraphQL
  resolvers, queue messages, Kafka events, gateway pushes, agent tools, lambdas,
  provider API methods, loops) from source into
  `crates/email_e2e/coverage/entrypoints.tsv`, so the list cannot go stale.
- `report` joins the `crates/email_e2e` scenarios' `evidence.json` records and
  nextest's `junit.xml` with the ledger, and says which email functions are
  proved, claimed or only performed on Gmail and Outlook. The ledger files are
  explained in `crates/email_e2e/AGENTS.md` (Coverage).

## Start here

- `crates/email_e2e/coverage/sources.toml`: where each kind is looked for
  (`src/sources.rs` is its schema).
- `src/list.rs` + `src/list/`: one module per kind; `src/list/http.rs` walks
  routers, `src/repo.rs` resolves a path to its file.
- `src/report.rs`: the join and what counts as proved, claimed, waived,
  deferred, owned elsewhere or open. `src/report/ledger.rs`: the ledger files
  and atoms; `src/report/seen.rs`: which entry point a recorded request is;
  `src/report/gaps.rs`: the one gap list.

## Recipes

- Add a kind: `Kind` in `src/row.rs` → `src/sources.rs` and `sources.toml` →
  `src/list/<kind>.rs` → call it in `generate_from` → `Scenario::hits` in
  `src/report/seen.rs`.
- Add a subcommand: `Command` in `src/main.rs`.
- Add a condition an atom can ask: `Condition` in `src/report/ledger.rs`.

## Checks

- `cargo test -p xtask_email_coverage`
- `cargo x email-coverage list --check` (passes when the checked-in list is current).
- After changing an email route, resolver, message type or tool:
  `cargo x email-coverage list`, commit the file, and map the new entry point
  in `crates/email_e2e/coverage/functions.toml`.
- `just email-e2e-coverage` after a local `just email-e2e`; add `--enforce` to
  see what CI fails on.

## Gotchas

- Never skip what cannot be resolved: return an error naming `file:line`. A
  silently missing row makes coverage look better than it is.
- The router walker handles `let` bindings and one final expression; routes
  added in an `if`, by reassignment or through `&mut` are an error by design.
- A hand-listed `[[elsewhere]]` route must be registered in its file as
  `.route("<end of path>", <method>(..))`; comments and attributes don't count.
- A resolver's SDL type comes from code or a `[[graphql_type]]` mapping, never
  from a same-named field elsewhere; export `static_assets/schema.graphql` first
  for a new resolver.
- `list --check` ignores line numbers in `source`; `list` refreshes them.
- The report needs a complete `junit.xml` (it decides which records passed, by
  matching `NEXTEST_RUN_ID`); a retried pass counts but is listed as flaky.
- Ledger contradictions (an unmapped entry point, a function with no entry, an
  unknown name, an `#[ignore]` without `known bug: <id>`) fail with or without
  `--enforce`; coverage gaps fail only with `--enforce`, which CI uses.
- Only **proved** is covered: performed, checked in `checks.tsv`, and a product
  break in `proofs.tsv` made it fail on that provider. Without the proof it is
  **claimed**.
- Deferred, owned and dead code are not waived and have their own counts.
  A `bug = "<id>"` keeps a function open and its evidence unread.
- `--known-bugs <dir>` judges known-bug scenarios that pass; a directory without
  `junit.xml` fails, so update the job list in `email_e2e_coverage.sh` when a
  job runs out of such scenarios.

## Related

- `crates/email_e2e/AGENTS.md`

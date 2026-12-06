# The monorepo move

How Macro Connect moved from `macro-inc/macro-connect` into this repository,
decided 2026-12-05. What it takes to switch over is the
[cutover runbook](runbooks/monorepo-cutover.md).

## Layout

- Code: `crates/connect_*` and `services/connect_service` (package
  `connect_service`, binary still `connect_api`, so the ECS container, log
  stream prefix and runbooks keep their names). Registry apps live in
  `crates/connect_registry/apps`, mock vendor profiles and observations in
  `crates/connect_vendor_mock`: nix deploy builds only see the files of a
  binary's own crates.
- Infra: `infra/stacks/macro-connect`, Pulumi project `macro-connect`
  unchanged, so the stacks `macro-inc/macro-connect/{dev,prod}` are the same
  state. `Pulumi.*.yaml` copied byte for byte (less dev's two Stripe keys,
  below); no resource reshaped (a shared component changes URNs, and a
  replaced database, grant key or ALB can't be recovered).
- Everything else under `connect/`: records, docs, runbooks, tooling. One
  prefix keeps Tod's path change to a prefix and the docs' relative links
  intact. Skills in `.agents/skills/connect-*`, the only place they load from.
- Recipes in `tooling/just/connect.just` (`connect-test`, `connect-local`,
  `connect-integration`, `connect-known-bugs`, `connect-prepare-db`,
  `connect-tooling-test`, and `connect-for-stack` for a local Macro stack);
  generated workflows `connect_tests.yml` (mock stack, query data, on `main`
  and by hand) and `connect_nightly.yml` (its own file: Tod reads
  its latest run by name). Connect's Rust tests run in Main Tests.

## Crates

The binary parses arguments, starts telemetry, loads config once and calls
`connect_server`. Contexts are hexagonal crates:

| Crate | Owns |
| --- | --- |
| `connect_core` | The shared kernel: the domain `Error`, `Grant`, `CustomerApiKey`, the vendor retry policy, and the ports one context calls another through |
| `connect_accounts` | Customers, API keys, metering, signup, email verification |
| `connect_connections` | Sessions, authorize and callback, grants, refresh and the idle sweep, revoke, token export, OAuth clients, funnel, catalog API |
| `connect_gateway` | The MCP passthrough |
| `connect_api_connectors` | Connect's own MCP servers over vendor REST, and the Slack App Home |
| `connect_admin` | Operator keys, TOTP, `/admin` sign-in and dashboard |
| `connect_site` | Pages, stylesheet, fonts, catalog page, security headers |
| `connect_store` | Connect's Postgres: migrations, every query, its `.sqlx` |
| `connect_server` | Composition: config, wiring, router, background tasks, CLI commands, whole-app tests |

Plus `connect_registry`, `connect_client`, `connect_vendor_mock` and
`connect_integration`, as before. `connect_core` was added during the split:
without it the contexts depended on each other in a cycle. One store crate,
not one adapter per context, because some transactions span contexts and only
one crate then needs the second-database sqlx setup.

Frozen through the move, apart from [pricing and payment](#no-pricing-or-payment):
routes, status and error codes,
`connect_client::wire`, the schema and migration history, config key names
(one added, below),
the messages `grant refresh ok|failed|unavailable` (CloudWatch metric filters
match them), the container name.

## Macro's libraries

Used: `macro_config` and `macro_env_var` (config, read from
`APP_SECRETS_JSON`), `macro_entrypoint` (with metrics export off:
`without_metrics()`), `macro_tower_layers` (request tracing, trace headers),
`macro_aws_config`, the workspace dependency table and `workspace-hack`.
`rmcp` went to 3.10 for the whole workspace; OpenTelemetry down to Macro's.

Not used, on purpose:

- `upstream_error`. Vendor failure stays the frozen 502 `oauth_failed`;
  connections records `vendor_failed` / `vendor_unavailable` on spans instead.
- `ses_client`: HTML-only, `anyhow` errors, and its spans record sender and
  recipient addresses. Connect's small SES adapter stays behind its `Mailer`
  ports.
- `rate_limit`: it needs Redis, which Connect doesn't run; its throttles count
  in Postgres and memory.
- `macro_service_urls` for vendor hosts (they come from the registry) and
  `CONNECT_PUBLIC_URL` (it differs per stack).
- Doppler: the runtime secret stays the Secrets Manager secret Pulumi composes
  (`macro-connect-<stack>-runtime`, delivered as `APP_SECRETS_JSON`), a stated
  exception in the stack's `AGENTS.md`. Half of it is infra output, the rest
  is vendor client secrets in encrypted stack config; moving them means a
  person re-entering every vendor's client secret.

Own-app credentials, read before under keys built at run time
(`<APP>_CLIENT_ID`, `_CLIENT_SECRET`, `_RETIRED_CLIENTS`), are one key now,
`CONNECT_OWN_APP_CREDENTIALS` (app id to client, secret and retired clients).
Infra writes both shapes for one release so either image runs with either
secret.

## Database

Connect keeps its own database and migrator, run at startup; migrations moved
to `crates/connect_store/migrations` with the same file names, so deployed
`_sqlx_migrations` rows still match. Its queries are `query!` macros, but the
workspace's `DATABASE_URL` is MacroDB, so `connect_store`'s `build.rs` always
compiles them offline from the crate's own `.sqlx` (the one exception to
CS-09), whatever the environment says. `CONNECT_STORE_SQLX_PREPARE=1` turns
that off for `just connect-prepare-db`, which prepares on Postgres 17 (prod's
version). Tests keep `TestDatabase`, a fresh database from `template0`:
`#[sqlx::test]` can't work, because CI's `template1` carries MacroDB's
migration history.

## No pricing or payment

Decided 2026-12-06: the port carries none of Connect's pricing or payment
logic. Left out: the Stripe client and its config keys
(`CONNECT_STRIPE_SECRET_KEY`, `CONNECT_STRIPE_PUBLISHABLE_KEY`, and the dev
stack's `stripeSecretKey` and `stripePublishableKey`), invoices and
charging them, cards on file and the card page, per-user prices, the revenue
projection page, and the routes, error codes, wire fields and checks that
carried them ([what that changes at cutover](runbooks/monorepo-cutover.md#3-take-over-deploys-by-hand-first)).
Stays: call counting (`usage_daily`, `usage_users`, `/v1/account/usage`, the
dashboard's counts), suspension (set only by the operator), signup with email
verification (the signup call never asked for a card), and Stripe and PayPal as apps
Connect connects users to. The account's contact email keeps its name,
`billing_email`, in the wire, its error codes and the database.

The schema doesn't change: every migration stays byte for byte (sqlx refuses to
start when an applied one is missing or changed, and the early ones also make
the counting tables), and none is added. The table `customer_invoices` and the
`customers` columns `price_per_user_cents` (new rows still get its default),
`stripe_customer_id`, `card_brand`, `card_last4` and `card_added_at` stay, read
and written by nothing. Dropping them is a later migration, after the
cutover's rollback window; until then a macro-connect image still runs on the
schema.

No copy of the removed code is kept here. The code was imported once, at
macro-connect `23e9394`, and the PRs below remove pricing and payment from it;
the `code` import mode is retired ([history and drift](#history-and-drift)), so nothing
re-applies or stores it. Upstream code changes after `23e9394` are ported by
hand into the split crates, leaving upstream's pricing and payment changes
out. The `records` mode still re-runs and cuts those passages from the records
with hashed rows (`records/nopay.tsv`), so the removed text never appears here
either.

The removal is spread over the PRs that carry each piece (P0's import, P2's
split crates, P3's stack config, P4's tooling and CI, and the crate PRs P5 to
P11); these records already describe the result.

## Deploys stay off

`.github/services-config.json` has `macro-connect` with `deploy_enabled:
false`, it is not in the deploy dispatch list, and `deploy-pulumi-stack.yml`
refuses the stack. macro-connect's own repository deploys it until cutover;
two deployers of one Pulumi stack would race.

## History and drift

A squash import: replaying 460 commits would put people and vendor names
through the privacy check. macro-connect stays readable as the history.

- Code: imported once, at macro-connect `23e9394`
  (`connect/tooling/import/code/UPSTREAM`). The `code` mode is retired: it
  wrote the pre-split layout, and keeping it re-runnable meant keeping the
  removed pricing and payment code as patches. Only `UPSTREAM` and a `run` that
  refuses and points here are left. Upstream code changes after that commit
  are ported by hand into the split crates, then `UPSTREAM` moves to the commit
  ported ([how](runbooks/monorepo-cutover.md#syncing-from-macro-connect)).
- Records: `connect/tooling/import-from-macro-connect.sh <checkout> <commit>
  records` re-runs the `records` mode at any commit. It rewrites only the
  paths in `records/MANIFEST` and records the commit in `records/UPSTREAM`.
  Hand fixes to imported files are rows in its data files (`edits.tsv`,
  `paths.tsv`, `redact.tsv`, `nopay.tsv`, `denylist.txt`), so a re-run keeps
  them.

## Landing the PRs

Stacked PRs, all opened ready, none merged:

| Piece | PR | Base |
| --- | --- | --- |
| P1 records, docs, skills | [14192](https://github.com/macro-inc/macro/pull/14192) | `main` |
| P0 code import | [14194](https://github.com/macro-inc/macro/pull/14194) | `main` |
| P2 crate split | [14218](https://github.com/macro-inc/macro/pull/14218) | P0 |
| P3 infra | [14196](https://github.com/macro-inc/macro/pull/14196) | P0 |
| P4 tooling, CI | [14201](https://github.com/macro-inc/macro/pull/14201) | P0 |
| P12 local Macro stack | [14213](https://github.com/macro-inc/macro/pull/14213) | P4 |
| P5 platform libraries | [14233](https://github.com/macro-inc/macro/pull/14233) | P2 |
| P6 store | [14230](https://github.com/macro-inc/macro/pull/14230) | P2 |
| P7 OAuth store | [14254](https://github.com/macro-inc/macro/pull/14254) | P6 |
| P8 connections | [14232](https://github.com/macro-inc/macro/pull/14232) | P2 |
| P9 gateway, connectors | [14244](https://github.com/macro-inc/macro/pull/14244) | P2 |
| P10a accounts | [14242](https://github.com/macro-inc/macro/pull/14242) | P2 |
| P10b admin, site | [14240](https://github.com/macro-inc/macro/pull/14240) | P2 |
| P11 support crates | [14248](https://github.com/macro-inc/macro/pull/14248) | P2 |

Squash-merge every one of these PRs. `main` allows squash and rebase merges
(no merge commits); a rebase merge would also land the intermediate commits,
and the rebase steps below assume one commit per PR.

Order: P0; then P2, P3, P4 in any order (P12 after P4); then P5 to P11 in
any order (P7 after P6). P1 lands any time before P4: P4's m6 readout test in
`connect/tooling` reads `connect/docs/catalog.md`, which P1 adds, so without
it `Connect tests` fails on `main`. After each landing, for each child:

1. `git fetch origin && git rebase --onto origin/main <parent tip> <child>`,
   where `<parent tip>` is the parent branch's last commit (the squash merge
   replaced it).
2. Generated files conflict between siblings: take `origin/main`'s and
   regenerate, never hand-merge: `cargo x deps`
   (`.github/workspace-dep-closures.json`), `just hakari`
   (`crates/workspace-hack`, `Cargo.lock`), `cargo x workflows` (workflow
   YAML; `connect_tests.yml`'s push paths change once both P2 and P4 are in).
   Commit them, then check with `cargo x deps --check` and
   `cargo x workflows --check`.
3. `gh pr edit <n> --base main`, push with `--force-with-lease`.

Once P1 and P4 are both on `main`, whichever landed second (P4, if the order
above held) adds `connect/docs/catalog.md` to `OTHER_PATHS` in
`tooling/xtask/crates/xtask_workflows/src/workflows/connect_tests.rs` (and
bumps its length) and runs `cargo x workflows`, so a change to the catalog
runs `Connect tests`.

Two real conflicts, in whichever PR lands second:

- `services/connect_service/README.md` (P4 and P5): keep P4's run-locally
  line and P5's credentials lines.
- `crates/connect_server/src/run.rs` (P5 and P9): keep P5's body (graceful
  shutdown, `TaskTracker`) with P9's `router(components)` and no `Extension`
  layer, then `cargo fmt`.

Verified together on `connect-integration` at `f2e74c15cb` (every PR as it
stood then, merged; macro-connect `23e9394`; pricing and payment removed): 1,290 Connect tests
pass and 2 are skipped, the mock stack passes 58 of 58 apps, and both
end-to-end checks pass: A, the image built by nix against the mock vendors;
B, a local Macro stack connecting Linear through a local Connect and an
agent's tool call through it. The evidence is kept outside this repository.

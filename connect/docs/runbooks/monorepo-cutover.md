# Monorepo cutover

Moves Connect's development, deploys and its operator (Tod) from `macro-inc/macro-connect` to this
repository. Described, not done: each step names who does it. "The owner" is the person Tod reports
to. Why it is laid out this way: [the monorepo move](../monorepo.md).

## Before

- Every Connect PR of the monorepo move has landed (order and rebase steps in
  [the monorepo move](../monorepo.md#landing-the-prs)), and each
  `connect/tooling/import/*/UPSTREAM` equals macro-connect's `main`.

## Syncing from macro-connect

Until step 1, macro-connect keeps moving; sync at fixed points, not continuously (the last one was
`23e9394`). On a branch off `main`, inside `nix develop`:

1. Records: `connect/tooling/import-from-macro-connect.sh <macro-connect checkout> <commit>
   records`. The diff is upstream's change; if the import aborts, it names the row or address to
   add (`edits.tsv`, `paths.tsv`, `redact.tsv`, `nopay.tsv`, `roles.txt`). Commit
   `chore(connect): sync records to macro-connect <short id>`.
2. Code: there is no code import to re-run ([retired](../monorepo.md#history-and-drift)). List
   upstream's changes with `git -C <checkout> log --oneline <old>..<new> -- crates services tests
   registry`, where `<old>` is `connect/tooling/import/code/UPSTREAM`, and port each by hand into
   the split crates. New migrations go to `crates/connect_store/migrations` unchanged; changed
   queries need `just connect-prepare-db`. Leave upstream's pricing and payment changes out
   ([why](../monorepo.md#no-pricing-or-payment)). Write the new commit into
   `connect/tooling/import/code/UPSTREAM`.
3. Infra: port `infra/` changes by hand into `infra/stacks/macro-connect` (`Pulumi.*.yaml` byte
   for byte, less the Stripe keys).
4. `just hakari`, `cargo x deps`, `cargo x workflows`, then `just connect-test`,
   `just connect-local check`, `just connect-prepare-db --check`, and
   `python3 connect/tooling/import/records/records.py check-paths` (0 missing).

## 1. Freeze (Tod's owner)

- Add a dated line to Tod's charter: Tod stops merging to macro-connect.
- Disable macro-connect's `deploy.yml` and `nightly.yml` (Actions UI or `gh workflow disable`).
- A last sync, as above, at macro-connect's final `main`. Land it.

## 2. Decide and set (the owner)

- Who merges Tod's Connect PRs here. Today he merges his own in macro-connect, and in this
  repository he may not merge without approval (his `macro-merge` guard enforces it). Records
  change several times a day.
- Whether records stay here at all. The alternative keeps `submissions/` and `STATUS.md` in
  macro-connect; one line in `connect/tooling/import/records/held.txt` does that.
- Records policy: ticket or mail citations in records (the exception `connect/AGENTS.md`
  states), people other than the owner by role (the records import already rewrites Macro staff
  and vendor contacts), and role-mailbox domains for `tooling/pii/exceptions` (only humans add
  them).
- Prod cadence: Macro deploys prod on a GitHub release; Connect's rule since 2026-11-05 is "prod
  follows dev on every green main".

## 3. Take over deploys (by hand first)

What the first deploy from here changes, beyond the image:

- **Logs.** The service logs through `macro_entrypoint`: one JSON object per line, not plain
  text. The frozen `grant refresh ok`, `grant refresh failed` and `grant refresh unavailable`
  messages are inside those lines, and the metric filters in `alerts.ts` (quoted-term patterns)
  still match each on its own line: checked with `aws logs test-metric-filter` (read-only)
  against a mock-stack log. After the deploy, confirm the three metrics still get data points.
- **Telemetry.** The task's plain environment sets `ENVIRONMENT` and
  `OTEL_TRACES_SAMPLER=always_off`, and the binary turns OTLP metrics export off: no collector
  runs beside the task, so nothing tries to export.
- **Credentials.** The runtime secret carries `CONNECT_OWN_APP_CREDENTIALS` (per app: client id,
  secret and `retired` clients) alongside the old `<APP>_CLIENT_ID`, `<APP>_CLIENT_SECRET` and
  `<APP>_RETIRED_CLIENTS` keys, so the new image and a rollback to the old one both start.
- **No pricing or payment** ([the decision](../monorepo.md#no-pricing-or-payment)). These answer
  404: `/v1/account/invoice`, `/v1/account/payment-method`, `/card/*`, `/assets/card.js`,
  `/v1/operator/customers/{id}/invoice` and its `/charge`, `/v1/operator/invoices`,
  `/admin/projections` and its `.js`. `GET /v1/account` loses `price_per_user_cents` and `card`;
  the operator's customer JSON loses `stripe_customer_id` and `current_period.amount_cents`; a
  price an old client still sends is ignored. Dev's runtime secret stops carrying
  `CONNECT_STRIPE_SECRET_KEY` and `CONNECT_STRIPE_PUBLISHABLE_KEY` (prod never had them). The
  database keeps the old table and columns, so a rollback still runs. Nothing is done to Stripe:
  the dev sandbox keeps its test customers, draft invoices and test cards.

Steps:

- From `infra/stacks/macro-connect`: `pulumi preview --diff --stack macro-inc/macro-connect/dev`,
  read it (no replace or delete; the task definition, and the secret's added key and, on dev, its
  two removed Stripe keys), then
  `pulumi up`. Then the checks `deploy.sh` runs (the serving task is the new one, `/health`,
  `/v1/catalog`, `catalog-sync.ts`), then `connect_integration --live` against dev. Then prod the
  same way.
- Remove the `macro-connect` refusal in
  `tooling/xtask/crates/xtask_workflows/src/workflows/deploy_pulumi_stack.rs`, set
  `deploy_enabled: true` for `macro-connect` in `.github/services-config.json`, add it to
  `SERVICES` in `tooling/xtask/crates/xtask_workflows/src/workflows/deploy_service_generic.rs`,
  and run `cargo x workflows`.
- The IAM role `macro-connect-ci-<stack>` trusts the old repository by id: remove or retarget it
  in the same hand-applied change.
- One release after cutover, once the rollback image reads `CONNECT_OWN_APP_CREDENTIALS`: stop
  writing the per-app keys in `infra/stacks/macro-connect/index.ts` and drop
  `legacy_lookup` from `crates/connect_server/src/config.rs`. In the same change, move what
  still sets the per-app keys in the process environment to `CONNECT_OWN_APP_CREDENTIALS`:
  `connect/tooling/local.sh` `integration` and `acceptance` (and its header), and the manual
  run in `connect/docs/autodesk/local-e2e.md` (an `edits.tsv` row, or upstream before the
  freeze).

## 4. Switch Tod

Change what the table below lists in Tod's repository, run his tests, restart his units.

## 5. Freeze the old repository

- Replace macro-connect's README and `AGENTS.md` with a pointer here, and archive it on GitHub.
  Don't delete it: it holds the history and the demo videos the records link to.
- Remove `~/macro-connect` from Tod's machine only once nothing in his guards and worktrees names
  it.
- Roll the Stripe sandbox's API keys, which only macro-connect holds (its dev stack's
  `stripeSecretKey` and `stripePublishableKey`, and its CI's `STRIPE_TEST_SECRET_KEY` and
  `STRIPE_TEST_PUBLISHABLE_KEY`); this repository needs none of them. Keep the sandbox itself:
  it is also the Stripe app's test account ([test accounts](../test-accounts.md)), and rolling
  its API keys leaves that app's OAuth grants and live check alone.

## 6. Later, separately

Doppler for the runtime secret; Datadog sidecars and shared alarms; a post-deploy check workflow
replacing the tail of `deploy.sh`; sqlx 0.9 (replaces `connect_store`'s
`build.rs`).

## What changes in Tod

Paths are in Tod's repository, checked at its commit `ab6b0d9b` (2026-12-05).

| File | Now | After |
| --- | --- | --- |
| `behavior/context/config.ts` | `connectName = "macro-connect"`; `connectRepo` `~/macro-connect`; `connectGithub` `macro-inc/macro-connect`; `connectWorktrees`; `connectBranch` | `~/macro`, `macro-inc/macro`, Macro's worktree folder; a new `connect/` prefix setting |
| `behavior/capabilities/test/connect-checkout.test.ts` | Allowlist of the files that may name `connectRepo` | Changes with the config rename |
| `behavior/context/github.ts` | Reads Connect's `main` by repository-relative path | The same on `macro-inc/macro`, under `connect/` |
| `behavior/capabilities/heartbeat/config.ts` | `prBranchPrefix: ""`, `submissions`, `STATUS.md`, `docs/roadmap.md`, `docs/runbooks/prod.md` | `connect/` paths |
| `heartbeat/live.ts` | `gh pr list -R <connectGithub>`, 50 open and 20 merged; reads submissions and docs from `main` | A Connect filter (title scope `connect`) applied before the limits: most of Macro's PRs aren't Connect's |
| `heartbeat/index.ts`, `heartbeat/collect.ts` | Read the submissions directory and docs from `connectGithub`'s `main` | Follow the config |
| `heartbeat/prompt.ts` | "A failed latest Deploy run on `connectGithub` means prod is behind"; `STATUS.md` and roadmap | Macro's deploy workflows are not Connect's: name Connect's deploy run, new paths |
| `behavior/capabilities/mail/config.ts` | `submissionsDirectory = "submissions"`; a comment on macro-connect's browser | `connect/submissions` |
| `mail/ports.ts`, `mail/context.ts`, `mail/vendors.ts` | Read that directory on `main` | Follow the config. Vendor matching reads only `https` portals, so the "at" form of role mailboxes doesn't affect it |
| `behavior/capabilities/tasks/config.ts` | `submissionsDirectory`, `connectionsCsv = "docs/research/vendor-auth.csv"` | Both under `connect/` |
| `tasks/index.ts`, `tasks/tracker.ts`, `tasks/submissions.ts`, `tasks/DESIGN.md` | Docs say "the Connect repository's main" | Wording |
| `behavior/capabilities/connectchecks/config.ts` | `checkPackage = "connect_integration"`, `nightlyWorkflow = "nightly.yml"`, worktree `<connectWorktrees>/tod-live-check` | Package unchanged; `connect_nightly.yml` on `macro-inc/macro`; a Macro worktree |
| `connectchecks/command.ts` | Builds in Macro's dev shell with `--target-dir <worktree>/target`; runs `<worktree>/target/debug/connect_integration` | Unchanged mechanism; a far longer first build in a Macro worktree |
| `connectchecks/decide.ts` | Prose "the Connect repository's docs/roadmap.md" and "nightly workflow" | The new path and workflow |
| `behavior/capabilities/mail/triage.ts` | `heartbeatRepo = /^macro-inc\/macro-connect\b/i` | Connect's CI mail now comes from `macro-inc/macro`: tell it apart by workflow name (`connect_tests`, `connect_nightly`). The alarm pattern is unchanged |
| `behavior/capabilities/bugs/` (`config`, `model`, `guide`, `ingest`, `index`) | `macro-inc/macro-connect`, ids `pr-macro-connect-<n>` | One repository; old ids stay readable |
| `behavior/capabilities/ledger/` (`config`, `decide`, `context`, `rows`) | `connectRepoName`, refs `macro-connect#<n>` | `macro#<n>`; old refs still parse |
| `behavior/capabilities/work/` (`builders`, `prompt`, `supervise`) | Builder worktrees of `~/macro-connect`; `--add-dir <connectRepo>` | Macro worktrees only |
| `behavior/capabilities/tools/config.ts`, `tools/index.ts` | `cdp: bun <connectRepo>/tooling/browser/cdp.ts`; the sign-up agent gets `--add-dir <connectRepo>` | `connect/tooling/browser/cdp.ts` in the Macro checkout (`browser/config.ts` and `browser/DESIGN.md` only mention it) |
| `behavior/agent/profile.ts`, `capabilities/calls/brain.ts` | `directories` / `additionalDirectories: [config.connectRepo]` | The Macro checkout |
| `behavior/agent/guards/config.ts` | `todRepository` and `todRepositoryPath` count macro-connect as Tod's own | Drop it, or keep it as history; Connect work now falls under the Macro guards |
| `behavior/agent/guards/macro-start.ts` | New Macro work starts from a fresh `origin/main` through `macroWorktree`; `~/macro` is the owner's tree | Applies to Connect work too: Connect builders use `macroWorktree` |
| `behavior/agent/guards/macro-merge.ts` | `TOD_MERGE_APPROVED` is needed to merge in `macro-inc/macro` | Now covers Connect PRs (step 2 decides) |
| `behavior/agent/guards/no-pull.ts` | Names macro-connect | Updated with the guard config |
| `behavior/capabilities/{owns,heartbeat,chat}/prompt.ts`, `console/SKILL.md` | Prose paths, `bin/tod connectDoc '{"path":"STATUS.md"}'` | New paths |
| Record-writing in his prompts | Writes vendor addresses, contacts' and Macro staff's names into records | Roles instead of names, `local at domain` addresses; otherwise his commits here fail the PII commit hook and `just check` |
| Runs of `connect/tooling/signup-check.ts` | Signed up with a built-in probe inbox | Set `CONNECT_SIGNUP_PROBE_INBOX` to that inbox, or pass `--email` and `--inbox` |
| Runs of macro-connect's `tooling/signup-check.ts` | Adds a test card by default | Against the port, use this repository's copy (no card step), or pass `--no-card` |
| `behavior/capabilities/customers/wire.ts` | `OperatorCustomer` requires `price_per_user_cents`, `stripe_customer_id` and `current_period.amount_cents`; `Invoice`, `customerInvoice`, `invoices`; `provisionCustomer`'s `pricePerUserCents`, `stripeCustomerId` and `checkPrice` | Removed before cutover: the port's customer JSON has none of these fields, so parsing fails, and the invoice routes answer 404 |
| `behavior/capabilities/dashboard/page/customers.ts` | Sums `amountCents` | Removed with the field |
| macro-connect's roadmap and `STATUS.md` | M8's "one real charge on prod" and the Stripe activation item | Gone from this repository's copy; drop them there too, then re-cut or delete the `nopay.tsv` rows that matched them (a row that matches nothing aborts the records import) |
| `behavior/capabilities/dashboard/page/demo.ts` | Demo data `repo: "macro-connect"` | Cosmetic |
| `AGENT.md` (and its decisions log) | "its own private repo"; "(checkout: ~/macro-connect)"; the Connect repo's `docs/plan.md`, `STATUS.md`, `submissions/`; AWS "in the Connect repo"; "In macro-inc/macro-connect I own everything"; "prod Connect follows dev" | Per step 2's decisions, dated |
| `README.md` | The macro-connect browser; `~/macro-connect` (the product) | The new ones |
| `behavior/**/test/` (39 `*.test.ts` and helpers; `connectchecks/test/command.test.ts` pins `gh run list -R macro-inc/macro-connect --workflow nightly.yml`) | Pin the old paths and commands | Updated with the code |
| `state/memory/**` | History naming macro-connect | Unchanged |

Unchanged for Tod: the dev and prod hosts, customer keys, the `connect_integration --live --json`
report, the `connect-tod` GitHub identity (already a member here), the Macro task tag
`macro-connect`, the AWS alarm names (`macro-connect-(dev|prod)-…`), and the dashboard's
Cloudflare Access team domain.

# CI on pull requests

CI runs on a pull request only when someone adds the `run-ci` label. The `PR CI`
workflow then runs every check on the PR's head commit, removes the label, and
reports the result as the `CI gate` commit status on that commit. Each push
leaves the new commit at `Not run on this commit`, so a PR can merge only after
a passing run on its latest commit.

Run CI deliberately: at a checkpoint, a coherent locally tested chunk you want
real CI on before building further, or when you think the PR is done. Never
after every push, and never instead of local checks.

If the label starts nothing and `CI gate` says `PR CI can't start`, the PR
conflicts with `main` or was last pushed before `PR CI` existed: merge `main`
in, push, and add the label again.

`PR CI` runs the static, verification and code generation checks: lint,
types, clippy, ast-grep rules, the Python repository checks in `checks/`
(always, with no path filter, including the fix-PR postmortem check), generated
code, migrations and schemas. Of the
web app's Vitest suite it runs only the files a change can break: those it
changes and those importing what it changes (`Test (changed files)`, `vitest
--changed` against `main`). It runs none of the workspace Rust, functional or
browser suites, nor the whole Vitest suite; [Main tests](#main-tests) run them
after the merge. Typecheck still runs a
few small package tests beside their type checks (such as the SDK docs and
the Lexical Service endpoints) and the CAPTCHA vision lab's `check:gate`.
Run the tests your change affects before you ask for CI.

`PR CI` builds no desktop installer either. Desktop tags build and launch
the macOS, Linux and Windows apps; to try a branch's Windows installer first,
run `gh workflow run desktop_windows.yml --ref <branch>` (unsigned, never
published).

`PR CI` builds no web bundle and no service binary: Typecheck catches what
fails a web build, and every push to `main` builds the real bundle and
binaries for the dev deploy. A limit only the bundle checks, such as the
10 MB chunk size CloudFront still compresses, first fails that deploy, so add
`web-preview` to a PR that grows the bundle. Two labels ask for more, and
neither gates a merge or a store release:

- `web-preview` builds the app and deploys it to
  `<branch>-<id>-preview.macro.com`, and comments the link. While the label
  stays on, each push redeploys (`web_preview.yml`). A fork's PR gets no
  preview.
- `pulumi-preview` previews the Pulumi stacks the PR changes against dev and
  comments the diff, then removes the label (`pulumi_preview_pr.yml`). Every
  push to `main` applies the same stacks to dev, so ask for one before merging
  a stack change you want to see first. A fork's PR gets no preview; remove
  the label by hand.

The [`run-ci` skill](../../.agents/skills/run-ci/SKILL.md) has the commands,
what each `CI gate` state means, re-runs, and fork PRs. The workflows are
generated from Rust; see the
[workflows rule](../../.agents/rules/infra/github-workflows.md).

## Main tests

`Main Tests` (`main_tests.yml`) runs the suites that used to run on every pull
request: the web app's Vitest shards, functional and browser suites
(`web-app-tests.yml`) and the workspace's nextest suite against Postgres and
Redis (`cloud_storage_tests.yml`). It runs on pushes to `main` that change
what they test, queued like the email suites below (one run at a time, never
cancelled, only the newest push waiting), nightly at 03:00 UTC, and by hand
(`gh workflow run main_tests.yml`). Only pushes and the nightly run post to
Macro Alerts; a run by hand posts nothing, and one on `main` that passes
counts as a pass.

A push tests the changes since the newest commit `Main Tests` passed at that
`main` still descends from (its first job, `Find the last pass`), not just
the pushed commit: the path filters and the nextest package selection read
that range, so the pushes it skipped or replaced, and the failing ones until
a run passes, are covered. A range that changes a suite's workflow
(`web-app-tests.yml` or `cloud_storage_tests.yml`) runs all of that suite;
one that changes `main_tests.yml`, the workflow generator or a composite
action runs every suite. The nightly run, a run by
hand, a push with no pass to compare with, and a run that cannot read its
own history run every suite.

On `main` the suites use caches no pull request job writes, so a pull
request cannot leave files there that `main`'s verdict reads: runner volumes
and remote sccaches of their own (`main-tests` and `main-tests-web`),
code-mode assets built on that volume, and a nextest package selector built
from the tested tree. Namespace keeps only what a passing job writes to a
volume, so a failing Vitest shard also saves its module cache to the Actions
cache, and every shard restores the newest such copy over the volume's. They skip the Nix seed and wasm package HTTP cache.
Only a run of `main` itself uses them: the base job compares the ref
case-sensitively, since an expression's `==` would also match a branch
named `Main`. This keeps pull request builds out by name, not by
permission: Namespace's cache token can write any remote cache in the
workspace, and any job naming a volume's cache tag can update it. A hard
boundary needs Namespace's restriction of cache updates to `main`.

A run by hand on a branch (`gh workflow run main_tests.yml --ref <branch>`)
tests everything on that branch and posts nothing; use it before merging a
change you expect to break the suites, as you would run them locally. It
uses the pull requests' caches (`rust-ci`, `web-ci`), not `main`'s.

### When main tests fail

The last job, `Tell Macro Alerts`, is the email suites' alert job (below):
it posts when the pushes or the nightly run turn red; a pass after that is
recorded and noted in the job summary, without a post. The message names the commit, the commit `Main Tests` last
passed at, the commits since with their pull requests and authors, the jobs
that failed with their step, and the test cases the JUnit reports name
(artifacts `main-tests-report-*`: the Vitest shards and each nextest run,
including the Deno and OpenSearch ones). The functional and browser suites
write no JUnit report, and a job that failed before its tests ran has none:
the message then names only the job and step. A failure stops nothing behind
it: nextest runs every workspace test, the Deno and OpenSearch runs follow a
failed workspace run, and the browser suites after the sign-up suite run
when an earlier one fails. The run shows every failure; the message names
each failed job's first failed step and the first eight failed tests.

1. Open the run and the failed job's log.
2. Run the failing test locally: `bun run test <file>` in `apps/web`,
   `bun run test:functional`, the browser suite's `just test-*-browser`
   recipe, or `just rust-nextest -p <package> <test>`.
3. Find the change among the commits the alert lists; its author fixes it
   forward, or reverts it, with a pull request as usual. Never revert a
   migration: fix forward.
4. It passes on a re-run: it is flaky. Re-run the failed jobs to clear the
   alert, and fix or delete the flaky test.

`CI gate`, and so merging, does not wait for `Main Tests`.

## Post-merge CI train

When the repository variable `POST_MERGE_TRAIN` is set (`shadow` or `active`),
the post-merge CI train replaces monolithic `Main Tests` with one stateless
coordinator (`train_coordinator.yml`) and four independent CI lanes running on
`main`:

| Lane | Workflow | Commit status | What it runs | Lookahead feedback |
| --- | --- | --- | --- | --- |
| `static` | `train_static.yml` | `train/static` | Rust check/clippy/fmt/shear, GraphQL compat, Web typecheck/Biome/codegen, Python repo checks, ast-grep, generated workflows, proto, cargo-deny, Nix/SDK/infra checks | Yes (1+ commit / 2m) |
| `web` | `train_web.yml` | `train/web` | Sharded Vitest unit suite (`web-app-tests.yml` with `units_only=true`) | Yes (5+ commits / 5m) |
| `rust` | `train_rust.yml` | `train/rust` | 3-way sharded workspace `cargo-nextest` + Deno + OpenSearch (`cloud_storage_tests.yml`) | Checkpoint only |
| `e2e` | `train_e2e.yml` | `train/e2e` | 2-way sharded functional Playwright, UI browser suites, and 4-way sharded PPTX browser suite (`web-app-tests.yml` with `e2e_only=true`) | Checkpoint only |

### How checkpoints, carry-forward, and `last-green` work

1. **Pinned checkpoint (`refs/heads/train/checkpoint`)**: the coordinator pins
   `train/checkpoint` to one commit `P` until every gating lane records an
   immutable `train/<lane>` commit status on `P`. All four lanes test the same
   exact tree without moving under each other.
2. **Zero-runner carry-forward**: when `train/checkpoint` advances to a new
   commit `P`, the coordinator runs a blobless two-tree `git diff-tree` against
   each lane's newest verified ancestor. If zero files matching that lane's
   inputs changed (e.g. a web-only fix-forward while `rust` already passed), the
   pass carries forward immediately with zero runner spend.
3. **Reusable fast feedback**: while `rust` or `e2e` finish a checkpoint, fast
   lanes (`static`, `web`) look ahead on `main` (`mode=feedback`) in separate
   concurrency groups. Their passes attach `train/<lane>` statuses directly to
   the tested `GITHUB_SHA` and are reused automatically when `train/checkpoint`
   rolls forward to that commit.
4. **Monotonic `last-green` & automatic dev deploys**: once all four lanes pass
   on `P`, the coordinator advances `refs/heads/last-green` via non-force
   GraphQL compare-and-swap (using `LAST_GREEN_TOKEN` so the ref update fires
   `Deploy on Push`). Set repo variable `POST_MERGE_TRAIN_HOLD=true` to freeze
   `last-green` during an incident while lanes keep running and alerting.
5. **Nightly full sweep**: at 03:03 UTC (and via `gh workflow run
   train_coordinator.yml -f force_full=true`), the coordinator dispatches all
   four lanes with `base=""` and carry-forward disabled to catch any path-filter
   blind spot.

### Structured failure events and warm cloud bisection

Every lane's closing job (`Report lane verdict`) parses JUnit XML artifacts from
Vitest, `cargo-nextest`, and Playwright (functional, UI, and PPTX), detects
failed or timed-out jobs, ranks suspect commits by changed-path intersection,
and broadcasts a machine-readable JSON event (`macro.ci.lane_failed.v1`) to:

1. GitHub `repository_dispatch` (`event_type: ci-lane-failed`)
2. Optional HTTP webhook `POST_MERGE_EVENT_WEBHOOK_URL` (with Bearer secret
   `POST_MERGE_EVENT_WEBHOOK_TOKEN`) for automated repair agents
3. Macro Alerts (concise human summary, deduplicated against the lane's prior
   completed run so repeated checkpoints don't spam while any new failure alerts
   immediately)

To pinpoint the exact breaking commit in a multi-commit batch on the same warm
Namespace cache volumes and service containers:

```bash
just train-status                    # human summary (--json for agents)
just train-triage                    # failing lanes, jobs, and suspect commits
just train-bisect <lane> <good> <bad> <filter>
```

When `train_bisect.yml` confirms a transition boundary twice (rejecting flaky
tests), it broadcasts `macro.ci.culprit_identified.v1` (`ci-culprit-identified`)
to the same three channels.

### Landing directly on `main`

Once `POST_MERGE_TRAIN=active` and the repository ruleset on `main` allows
direct pushes:

- Engineers and agents can merge same-repo PRs immediately (`CI Gate Reminder`
  auto-clears `CI gate` while keeping the `run-ci` label available for
  on-demand pre-merge checks; fork PRs still require maintainer `run-ci`).
- Or push directly from a clean branch with `just land` (runs `just check`,
  rebases onto `origin/main`, and fast-forward pushes with automatic retry on
  push races — no lock wait).

### Rollout and instant rollback

1. **Prerequisites**: configure repository secret `LAST_GREEN_TOKEN` (fine-grained
   PAT or GitHub App token with `contents: write` on `last-green`, plus
   `actions: write` so dispatched lanes fire `workflow_run` immediately instead
   of waiting for the 5-minute schedule fallback), optionally
   `POST_MERGE_EVENT_WEBHOOK_URL` + `POST_MERGE_EVENT_WEBHOOK_TOKEN`, and
   protect `last-green` against force-push and deletion.
2. **Shadow mode**: set repo variable `POST_MERGE_TRAIN=shadow`. The four lanes
   replace `Main Tests`, cut `last-green`, and emit failure events while Dev
   still deploys from `main` and `PR CI` still gates PRs.
3. **Active cutover**: set `POST_MERGE_TRAIN=active`. `Deploy on Push` and
   `Dev Deploy Alert` switch cleanly to `last-green`, and same-repo PRs no
   longer block on `CI gate`. Optionally update `main`'s branch ruleset to allow
   direct fast-forward pushes for maintainers/agents.
4. **Instant rollback**: set `POST_MERGE_TRAIN=off` (or delete the variable) to
   revert immediately to `main` dev deploys, `Main Tests`, and required `PR CI`,
   or set `POST_MERGE_TRAIN_HOLD=true` to freeze `last-green` alone.

## Email end-to-end suites

`PR CI` does not run the email end-to-end suites, and `CI gate` does not
wait for them. The Rust scenarios (`email_e2e.yml`) and the browser suite
(`email_e2e_browser.yml`) run on pushes to `main`. A daily sweep at 21:00 UTC
(4pm EST, 5pm EDT) runs them with their tests kept for known bugs, and runs
the full-stack tier (`email_e2e_full_stack.yml`). Before merging a pull
request that changes email, calendar or the suites, run them on its branch
by hand: `gh workflow run email_e2e_browser.yml --ref <branch>` and `gh
workflow run email_e2e.yml --ref <branch>` (`-f known_bugs=true` adds the
known bugs). The [suite's README](../../apps/web/tests/email-e2e/README.md)
has the trigger table and the other commands.

The Rust suite includes real-server IMAP journeys. Its scenarios job starts
`docker/imap-lab/start.sh` for Dovecot, SMTP capture and a disposable local KMS
key; the search and known-bug jobs do not start that lab. Gmail and Outlook
continue to use their provider emulators. The IMAP
browser journeys run in `email_e2e_full_stack.yml`, which prepares the lab TLS
fixtures and starts the stack with `docker/imap-lab/browser-profile`.
`IMAP_LAB_REQUIRED=true` makes missing desktop or phone IMAP evidence fail that
tier's coverage check. Run that workflow on IMAP pull requests as well:
`gh workflow run email_e2e_full_stack.yml --ref <branch>`. See the
[lab guide](../../docker/imap-lab/README.md).

Each workflow's pushes to `main` queue as the dev deploys do: one run at a
time, never cancelled, and of the pushes that come meanwhile only the newest
waits; a newer push replaces (cancels) the one waiting. A replaced commit is
not run on its own: the next run tests the newer tree, which holds its
changes, so the commit is covered, and a failure points to the commits since
the last pass rather than to one commit. A push the path filters skip starts
no run, and the next run covers it the same way. The sweep queues apart, so a
push never replaces it. A run by hand and a re-run neither wait for nor
replace another run: a re-run in the queue would replace the push waiting
and test an older commit in its place (`concurrency` in `xtask_workflows`'
`email_e2e.rs`).

The channels suite (`channels_e2e.yml`,
[its README](../../apps/web/tests/channels-e2e/README.md#in-ci)) runs the same
way: on pushes to `main`, queued as above, and nightly at 04:00 UTC; not in
`PR CI`. On a branch, `gh workflow run channels_e2e.yml --ref <branch>`. Its
last job is the same `Tell Macro Alerts` job, so what follows holds for it
too, with the nightly run in place of the sweep.

The connectors suite (`connectors_e2e.yml`,
[its guide](../../crates/testing/connectors_e2e/AGENTS.md)) drives dev as two real test
accounts, so it runs only nightly at 05:00 UTC and by hand
(`gh workflow run connectors_e2e.yml --ref <branch>`): never on pull requests
or pushes. Its last job, `Tell the connectors channel`, is the same job posting
to the channel `CONNECTORS_E2E_ALERT_WEBHOOK_URL` names, so what follows holds
for it too, with the nightly run in place of the sweep; its report names the
failed scenarios, and the run's log has each one's error.

The CAPTCHA vision lab's browser tests (`captcha_vision_lab.yml`) are not in
`PR CI` either, because they stalled at random on the runners while Bun drove
Chromium. They run nightly at 06:00 UTC, on pushes to `main` that change
`packages/captcha-vision-lab`, and by hand
(`gh workflow run captcha_vision_lab.yml --ref <branch>`), and post no alert: a
failure is a red run. Their workflow's module says what they need to gate
again.

### When an email end-to-end alert fires

The last job of each of the three workflows, `Tell Macro Alerts`
(`xtask_workflows`' `email_e2e_alert.rs`), posts to the Macro Alerts channel
through the webhook the `cargo deny advisories` run uses. It posts for pushes
to `main` and for the sweep, never for a run by hand, and only when a run's
result differs from what the channel was last told: a red run posts the
failure when the channel shows the workflow passing. A green run when it
shows it failing posts `✅ Resolved` to the connectors channel, and nothing
to Macro Alerts, which is told of failures only (the channel webhook cannot
edit or thread): there the job summary holds the recovery, the job records
the workflow passing, and the failure post links the workflow's runs for the
current status. Pushes and the sweep are counted
apart, since only the sweep runs the tests kept for known bugs. The job's last
step records what the channel then shows, and the next run's job reads it; a
workflow's alert jobs run one at a time. A red run while the channel already
shows it failing, a run cancelled by hand, and a run that ends after a newer
run has ended post nothing; the job's summary says why. In the last case the
newer run's alert job tells the channel, or, if that job never runs (its run
was cancelled), the next run does. A push replaced while it waited starts no
job, so it posts nothing either: the next run that ends posts in its place,
and its failure names the last pass before it, so the changes since span its
commit. A run is red when one of its jobs failed or ran out of time; GitHub
lists a run with a job that ran out of time as cancelled, but its alert job
runs. A failed post records nothing, so the next run posts it again, as does
re-running the alert job while no newer run has ended. A re-run of a
flaky failure that passes records the workflow passing only while no newer run
has ended; otherwise the newer run's result stands.

The alert names the commit and its pull request, the failed jobs with the
step each failed at, the failed tests the coverage report names, the tests
kept for a known bug that now pass, and the commit the workflow last passed
at with the changes since. When the workflow last passed at the commit just
before, the author of the pull request it names looks first; otherwise, as
after replaced pushes and for the sweep, start from the changes since the
last pass.

1. Open the run. The summary of its coverage job lists what failed, and the
   coverage report is an artifact of the run: `email-e2e-coverage`,
   `email-e2e-browser-coverage` or `email-e2e-full-stack-coverage`. A failed
   job keeps its service logs (`email-e2e-logs-<part>`,
   `email-e2e-browser-logs-<shard>`, `email-e2e-full-stack-logs`) and the
   browser suite its Playwright traces (`email-e2e-browser-traces-<shard>`,
   `email-e2e-full-stack-traces`).
   The channels suite has one job and no coverage job: its summary has the
   ledger check, its report is `channels-e2e-report`, and a failed run keeps
   `channels-e2e-stack-logs` and `channels-e2e-results` (the traces).
2. Run the test locally: `just email-e2e <scenario>` for a Rust scenario,
   `just email-e2e-browser <test>` for a browser test, and the
   [full-stack tier's commands](../../apps/web/tests/email-e2e/README.md#the-full-stack-tier)
   for a `full-stack-*` test.
   For a channels test, start and seed a stack and run
   `just test-channels-e2e <instance> -g <test id>` from `apps/web`
   ([README](../../apps/web/tests/channels-e2e/README.md)).
3. A change broke it: fix or revert the change. It fails for a product bug
   that will not be fixed now: keep the test, asserting the right behaviour,
   and mark it as a known bug, so it stops gating. A Rust scenario gets
   `#[ignore = "known bug: <class id>"]`
   ([`crates/testing/email_e2e/AGENTS.md`](../../crates/testing/email_e2e/AGENTS.md)); a
   browser test gets `{ tag: '@known-bug' }` and a line in
   `ledger/waivers.tsv`
   ([README](../../apps/web/tests/email-e2e/README.md)). A bug that shows
   only in some runs is also tagged `@sometimes` (browser) or named under
   `[[intermittent_bug]]` in `crates/testing/email_e2e/coverage/waivers.toml` (Rust).
   A channels test is marked `knownDefect()` with a row in
   `ledger/known-defects.tsv`, or wraps the check in `failsSometimes` with a
   row in `ledger/intermittent-defects.tsv`.
4. Kept for a known bug and now passing: the bug is fixed, and the alert
   comes from the known-bug report, not from a gating test. Remove the
   `#[ignore]` and the `bug` line of its function in
   `crates/testing/email_e2e/coverage/functions.toml`, or the `@known-bug` tag and
   its waiver line, so the test gates again.
   The channels suite runs its known-defect tests in every run, so one that
   passes fails the run and is named with the failed tests as "marked as a
   known defect, and now passes": remove its `knownDefect()` and its row in
   `ledger/known-defects.tsv`.
5. "This commit passed in an earlier run" means the failure may be flaky:
   re-run the failed jobs, and treat a test that passes only on a retry as a
   defect of the test or the product.

Run the fix on its branch by hand, as above, before merging it. The next push
or sweep that passes records the workflow passing; nothing is posted to Macro
Alerts (the connectors channel still gets a recovery post).

## RustSec advisories

`cargo deny` reads the live RustSec advisory database. On a PR it fails only
on advisories against packages the PR adds to `Cargo.lock`: a name and
version the base's lockfile doesn't have. An advisory published against a
package already on `main` doesn't fail PRs. The daily `cargo deny advisories`
workflow fails on it instead, and a failed run posts to the Macro Alerts
channel. The CI owner fixes it on `main`: update the crate, or ignore the
advisory in `deny.toml` with a reason.

Locally, `cargo deny check advisories` reports every advisory, as the daily
run does.

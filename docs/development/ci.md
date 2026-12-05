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
types, clippy, ast-grep rules, generated code, migrations and schemas. It
runs none of the web app, workspace Rust, functional or browser suites;
[Main tests](#main-tests) run them after the merge. Typecheck still runs a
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
from the tested tree. They skip the Nix seed and wasm package HTTP cache.
Only a run of `main` itself uses them: the base job compares the ref
case-sensitively, since an expression's `==` would also match a branch
named `Main`. This keeps pull request builds out by name, not by
permission: Namespace's cache token can write any remote cache in the
workspace, and any job naming a volume's cache tag can update it. A hard
boundary needs Namespace's restriction of cache updates to `main`.

A run by hand on a branch (`gh workflow run main_tests.yml --ref <branch>`)
tests everything on that branch and posts nothing; use it before merging a
change you expect to break the suites, as you would run them locally. It
uses the pull requests' caches (`sccache-ci`, `web-ci`), not `main`'s.

### When main tests fail

The last job, `Tell Macro Alerts`, is the email suites' alert job (below):
it posts when the pushes or the nightly run turn red; a pass after that is
recorded and noted in the job summary, without a post. The message names the commit, the commit `Main Tests` last
passed at, the commits since with their pull requests and authors, the jobs
that failed with their step, and the test cases the JUnit reports name
(artifacts `main-tests-report-*`: the Vitest shards and each nextest run,
including the Deno and OpenSearch ones). The functional and browser suites
write no JUnit report, and a job that failed before its tests ran has none:
the message then names only the job and step.

1. Read what `Main Guard` (below) found: it posts to Macro Alerts when it
   finishes, naming a flake or the culprit, with the pull request that
   reverts or fixes it, and comments on the culprit's pull request. Review and merge that pull request as any other.
2. Otherwise open the run and the failed job's log.
3. Run the failing test locally: `bun run test <file>` in `apps/web`,
   `bun run test:functional`, the browser suite's `just test-*-browser`
   recipe, or `cargo nextest run -p <package> <test>`.
4. Find the change among the commits the alert lists; its author fixes it
   forward, or reverts it, with a pull request as usual. Never revert a
   migration: fix forward.
5. It passes on a re-run: it is flaky. Re-run the failed jobs to clear the
   alert, and fix or delete the flaky test.

`CI gate`, and so merging, does not wait for `Main Tests`.

### Main guard

When `Main Tests` turns red, its `Start the main guard` job dispatches
`Main Guard` (`main_guard.yml`) with the red commit, the commit it last
passed at, and the red run. Its triage job checks that the run is a
`Main Tests` run on `main` that failed at that commit. Then, for each suite
whose JUnit report names a failed test it can rerun (Vitest, and the main
nextest run; not the Deno or OpenSearch runs), up to three jobs:

1. **Find** runs only the failed tests (for Vitest, every test in their
   files) twice at the red commit. If either
   run passes, it reports a flake and changes nothing.
2. **Find** checks that they pass at the last green commit, then runs
   `git bisect` over the first-parent commits between the two, running only
   those tests at each, to the first commit that fails them. Each run starts
   from a clean tree (and, for the workspace suite, Postgres's application
   databases rebuilt and Redis flushed; roles survive); a commit the suite
   cannot be set up, built or select the tests at, a Vitest run that fails
   with no failed test (a config or import error), and a run killed by a
   signal (such as the out-of-memory killer) are skipped as untestable.
3. **Find** never lets a culprit be reverted that changes a path naming a
   migration or a backfill (any file or directory with `migrat` or
   `backfill` in its name, such as `migrations/`, a Durable Object's
   `surface_migration.rs` or `tooling/scripts/backfill-*.sh`), `infra/`,
   `.github/workflows/`, `.github/services-config.json` or a Worker's
   `wrangler` config: a revert cannot undo a migration or backfill already
   run or a stack already applied. It comments on the culprit's pull request, whose
   author fixes forward.
4. **Agent**, only when one is configured, gives it 20 minutes to fix
   forward and keeps what it changed as a patch.
5. **Propose** sets the suite up again on `main`. If the failed tests pass
   there now, it proposes nothing. It keeps the agent's fix only if it
   edits only files the culprit changed, no test file, test setup or
   support (`testing/`, `test-utils/` and the like) or test config and no
   file with a test in it, adds no skip, removes no assertion, and the
   failed tests pass with exactly that tree. These are name and content
   heuristics, not proof: a helper only tests use, under an ordinary name,
   passes them. Otherwise it reverts the culprit on `main-guard/revert-<sha>` off
   `main` and keeps the revert only if the failed tests pass with it. A
   revert that conflicts is abandoned and the author fixes forward.

The report job trusts nothing the test jobs wrote but their text, since
those jobs ran the code under test. It publishes only a proposal whose
propose job succeeded (a propose job that succeeded without a readable
artifact fails the report job), and checks it against `main`'s own history
and the run's inputs: the culprit is a first-parent commit of `main` after
the last green commit and up to the red one, touching no protected path;
the commit applies as one commit onto a commit of `main` at or after the
red one; and its tree is exactly the culprit's revert rebuilt there, or,
for a fix, changes only files the culprit changed, none of them with an
unusual character in its name, a test, test setup or test config, or a
file with a test in it before or after. That the failed tests pass with
it, and that the culprit is the commit that failed them, rest on the
guard jobs' word: `PR CI` runs no test suite, so the reviewer, by running
the failed tests on the branch, checks it, and `Main Tests` does after
the merge. Then it reads the title and body, pushes the branch without
forcing, opens a pull request, checks its head is that commit and labels
it `run-ci` (taking off a label left from an earlier attempt first),
comments on the pull request GitHub associates with the culprit's commit
unless a comment there already carries the culprit's marker (whoever
wrote it; two runs at once can both comment), and tells Macro Alerts. It
comments on a protected, conflicting or unresolved culprit the same way,
from a find or propose job that succeeded, for a culprit in the run's
range. A publication that fails fails the job after the message is sent,
so re-running it retries; a branch already holding one commit with the
same parent and tree is not pushed again. Nothing merges or pushes to `main`
without review: the pull request goes through `CI gate`, review and branch
protection like any other. A failure no report names (the functional or
browser suites, the Deno or OpenSearch runs, a job that failed before its
tests) is not bisected; the message says so.

It needs, set by a repository admin: an environment named `main-guard`
whose deployment branches are limited to `main`, holding the two secrets
below as environment secrets (not repository secrets, which a run of a
branch's copy of the workflow could read); and a branch ruleset that lets
only the guard's bot create or update `main-guard/*` branches. Without
it, someone who pushes to a guard branch between the report job's checks
and its label gets `PR CI` run on their commit, and a branch created at
the proposal's base meanwhile is fast-forwarded rather than refused.

| Setting | Kind | What for |
| --- | --- | --- |
| `MAIN_GUARD_TOKEN` | secret | Pushes the branch, opens and labels the pull request, and comments on the culprit's. A fine-grained bot account token with contents and pull requests write on this repository, no workflows scope, and no bypass of branch protection, rotated on a schedule. A GitHub App's installation token expires within an hour, so using an App needs a step added that mints the token in the job from the App's key. Not `GITHUB_TOKEN`: its `labeled` event cannot start the label-only `PR CI`. Unset, the guard reports the branch it would have pushed and tells no author. |
| `MAIN_GUARD_AGENT` | variable, optional | The fix-forward agent's command, run in a checkout of `main` on a plain runner. It reads its task from `MAIN_GUARD_TASK`, edits files and exits. Unset, the guard reverts. |
| `MAIN_GUARD_AGENT_KEY` | secret, optional | The agent's API key, which its command reads. Only the agent job has it; no job that runs the tests does. The agent runs `main`'s reviewed code, which can read the key, as deploy jobs already read theirs; use a key scoped to this use with a spend limit. |
| `MACRO_BUILD_ALERT_WEBHOOK_URL` (variable), `MACRO_BUILD_ALERT_BOT_TOKEN` (secret) | existing | Macro Alerts. |

The find and propose jobs check out `main` without credentials, hold no
secret, and mount no volume pull request jobs write: their runners have the
`main-guard` cache tag. The workspace suite's jobs use no remote cache, so
no Namespace token reaches the tests; sccache and code-mode assets stay on
that volume.
The agent job holds only the agent's key. Only the report job holds
`MAIN_GUARD_TOKEN`, and it runs no code from the repository. `Start the
main guard` needs `actions: write` to dispatch.

`workflow_dispatch` only starts a workflow whose file is on the default
branch, so `Main Guard` can only start once `main_guard.yml` is on `main`.
`Main Tests` dispatches it with `--ref main`, so a change to it takes effect
when it merges. Run it by hand on a past failure with `gh workflow run
main_guard.yml --ref main -f red_sha=<sha> -f green_sha=<sha> -f
run_id=<run id>`. One run per red commit runs at a time. A run of another
branch's copy of the workflow skips its jobs; since an expression's `==`
ignores case, a branch named `Main` reaches the triage job, which compares
the ref exactly and stops, as the report job does too.

What it does not prove:

- Each probe resets the tree, Postgres and Redis, but reuses the job's
  toolchain, `node_modules` and code-mode assets; a culprit that only
  breaks with a fresh dependency install can bisect to the wrong commit,
  and the propose job's rerun on `main`, on the same state, can repeat
  that verdict rather than reject it.
- A probe passes when the selected tests exit zero; a test that skips
  itself at a commit counts as passing there. Vitest runs every test in
  the failed tests' files, not only the failed ones, so another test in
  those files can decide a probe, and a passing file can hide a failing
  test deleted at a commit. nextest selects each failed test exactly but
  needs only one to match, so one passing test can hide another missing.
- The propose job tests on the `main` it checked out. If `main` goes green
  before the report job runs, the pull request is still opened; its own
  `PR CI` run and review decide it.
- Bisect assumes one break in the range. If the failed tests broke and
  recovered earlier in the range, it can name that earlier commit; the
  propose job usually then finds the revert does not make `main` green
  and proposes nothing, but if the two changes interact, reverting the
  earlier one can turn `main` green anyway.
- It starts only when `Main Tests`' alert turns red from green, which is
  tracked separately for pushes and for the nightly sweep. A red push, a
  green sweep and another red push dispatch once, not twice; a dispatch
  that fails after the alert recorded red is not retried; and the push and
  sweep streams can each dispatch for the same red commit. A run that
  stays red (a second break on top of the first) starts nothing; run it
  by hand.
- The guard comments on the culprit only through a pull request GitHub
  associates with it on `main`; a commit pushed straight to `main` gets
  only the Macro Alerts message.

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
[its guide](../../crates/connectors_e2e/AGENTS.md)) drives dev as two real test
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
   ([`crates/email_e2e/AGENTS.md`](../../crates/email_e2e/AGENTS.md)); a
   browser test gets `{ tag: '@known-bug' }` and a line in
   `ledger/waivers.tsv`
   ([README](../../apps/web/tests/email-e2e/README.md)). A bug that shows
   only in some runs is also tagged `@sometimes` (browser) or named under
   `[[intermittent_bug]]` in `crates/email_e2e/coverage/waivers.toml` (Rust).
   A channels test is marked `knownDefect()` with a row in
   `ledger/known-defects.tsv`, or wraps the check in `failsSometimes` with a
   row in `ledger/intermittent-defects.tsv`.
4. Kept for a known bug and now passing: the bug is fixed, and the alert
   comes from the known-bug report, not from a gating test. Remove the
   `#[ignore]` and the `bug` line of its function in
   `crates/email_e2e/coverage/functions.toml`, or the `@known-bug` tag and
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

---
pr: 13628
title: "fix(ci): update the tests that keep Main Tests red on main"
date: 2026-12-04
area: "ci"
crates:
  - "call"
  - "agent_harness_service"
  - "web"
paths:
  - ".config/nextest.toml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "apps/web/scripts/desktop-signing.test.ts"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/lib/core/component/PreviewPendingPanel.test.tsx"
  - "apps/web/src/lib/queries/mutation-coverage.test.ts"
  - "crates/call/src/domain/service/test/scheduled_meeting_sessions.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
severity: ci
source: written
---

# fix(ci): update the tests that keep Main Tests red on main

[#13628](https://github.com/macro-inc/macro/pull/13628), merged 2026-12-04.

## Symptom

`Main Tests`, which runs the web and workspace suites after pushes to `main`
since #13031, failed on every run: Web App Test (1/3) and (3/3), the sign-up
browser suite, and the Cloud Storage nextest run.

## Root cause

Pull requests stopped running these suites, so PRs that changed behaviour
merged with their tests stale:

- #13165 sends a member of someone else's team into the app on Free; the
  sign-up browser test still expected the plan step (from Dec 3, 00:10 UTC).
- #13395 added `storage.resumeCallRecording` without classifying it for a run
  that sends nothing (from Dec 3, 20:33 UTC).
- #13402 made `sign_desktop_updates.sh` read the updater key from
  `apps/web/tauri/desktop-release.json` in the checkout; the test's temporary
  checkout had none (from Dec 3, 22:34 UTC).
- #13431 gave `PreviewPendingPanel` a query; its test rendered it without a
  `QueryClient` (from Dec 4, 01:44 UTC).
- #13540 added `resume_failed` to `announce_recording_stopped`, and #10895,
  merged 38 minutes later, added a test double with the old signature, so the
  `call` tests stopped compiling (from Dec 4, 01:56 UTC).
- #13555 added the time entity's planned-session declarations to the SDK;
  the routine drafting test still listed the tasks area without them (from
  Dec 4, 03:02 UTC, hidden behind the failures above).
- #13518 added four planned session mutations, each with its own optimistic
  updates, without declaring their strategy in the mutation coverage test
  (from Dec 4, 04:16 UTC, while this fix was in review).

The workflow hid the extent: the nextest `ci` profile kept fail-fast, so each
failing run stopped after about 2,000 of 31,921 tests; the Deno and
OpenSearch runs ran only after the workspace run passed; and the browser job
skipped its later suites once the sign-up suite failed.

## Fix

Each test follows its PR's intended behaviour. The `ci` nextest profile sets
`fail-fast = false`, the Deno and OpenSearch runs go on after a failed
workspace run, and each browser suite after the first runs once the job's
setup succeeded, so a run reports every failing test.

## How it was found

Reading the failed `Main Tests` runs on `main` job by job, and running the
affected tests locally.

## Prevention

`Main Tests` alerts the channel when `main` turns red. With nothing stopping
at the first failure, the first red run shows every failing test, and a
second break can't hide behind one already being fixed.

## Prior art

- [#13239](https://github.com/macro-inc/macro/pull/13239) `postmortems/2026/2026-12-03-pr13239-implement-current-accessors-in-the-agent-session.md`: a concurrent trait change broke a newly merged Rust test double; the fix brought the double up to the current signature.
- [#8467](https://github.com/macro-inc/macro/pull/8467) `postmortems/2026/2026-10-21-pr8467-restore-call-import-tests-after-the-provider-and.md`: two PRs passed CI independently and broke call tests together; the fix updated the fixtures to match both interfaces.
- [#13292](https://github.com/macro-inc/macro/pull/13292): the same no-send assertion was fixed by classifying new SDK writes with the reason they are safe.
- [#8043](https://github.com/macro-inc/macro/pull/8043) `postmortems/2026/2026-10-14-pr8043-preserve-updater-signing-key-bytes.md`: the signing test already supplies its key in its temporary directory.
- [#13371](https://github.com/macro-inc/macro/pull/13371) `postmortems/2026/2026-12-03-pr13371-let-connect-calendar-on-invites-and-drafts-grant.md`: a component test mounted a new query hook under a `QueryClientProvider`.
- [#13293](https://github.com/macro-inc/macro/pull/13293): #13165 left another browser test stale, fixed by following the new flow.
- [#11893](https://github.com/macro-inc/macro/pull/11893) `postmortems/2026/2026-11-23-pr11893-repair-main-s-web-type-check-test-selection-and.md`: a fixture merged against a provider replaced while it was in review.

Pattern: independently reviewed changes leave test doubles, fixtures and
browser expectations stale on the merged tree, and suites that no longer run
on pull requests first catch them on `main`.

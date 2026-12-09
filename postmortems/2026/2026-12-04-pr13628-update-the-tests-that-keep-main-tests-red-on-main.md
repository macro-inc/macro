---
pr: 13628
title: "fix(ci): update the tests that keep Main Tests red on main"
date: 2026-12-04
area: "ci"
crates:
  - "agent_tools"
  - "agent_harness_service"
  - "soup-filter-cache-adapter"
  - "xtask_local"
  - "xtask_workflows"
  - "web"
paths:
  - ".config/nextest.toml"
  - ".github/workflows/cloud_storage_tests.yml"
  - ".github/workflows/web-app-tests.yml"
  - "apps/web/src/features/agent-screen/browser-test/stubs/channels.ts"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/lib/i18n/browser-test/menus.tsx"
  - "crates/ai/primitives/agent_tools/src/tool_context/test/import_link_access.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/mail/test/viewer_inboxes.rs"
  - "docs/development/ci.md"
  - "services/agent_harness_service/src/routine_code/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/resources.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/agent_runtime_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/cloud_storage_tests/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_tests/test.rs"
severity: ci
source: written
---

# fix(ci): update the tests that keep Main Tests red on main

[#13628](https://github.com/macro-inc/macro/pull/13628).

## Symptom

`Main Tests`, which runs the web and workspace suites after pushes to `main`
since #13031, failed on every run: all three Web App Test shards, the
sign-up browser suite, and the Cloud Storage nextest run.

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
  `QueryClient` (from Dec 4, 01:44 UTC; #13700 fixed it on `main` at 07:33).
- #13540 added `resume_failed` to `announce_recording_stopped`, and #10895,
  merged 38 minutes later, added a test double with the old signature, so the
  `call` tests stopped compiling (from Dec 4, 01:56 UTC; #13621 fixed it on
  `main` at 04:16).
- #13555 added the time entity's planned-session declarations to the SDK;
  the routine drafting test still listed the tasks area without them (from
  Dec 4, 03:02 UTC, hidden behind the failures above).
- #13518 added four planned session mutations, each with its own optimistic
  updates, without declaring their strategy in the mutation coverage test
  (from Dec 4, 04:16 UTC, while this fix was in review).
- #13632 added `StartTimerWithoutSession` and `StopTimerWithoutSession`, the
  timer writes sent again to a server from before planned sessions, also
  without a policy (from Dec 4, 05:15 UTC).
- #13635 added the `ReplacedPlannedSession` object without a description,
  which the schema test requires of every type but the built-in ones (from
  Dec 4, 06:43 UTC).
- #13644 added the Word editor's "still processing" toast text to the entity
  actions messages, which the translated menus browser test reads as a menu
  label, so it reported the sentence as clipped in every language (from
  Dec 4, 06:53 UTC).
- #13808 made the New button measure its label with `createElementSize`,
  which the Agents sidebar test's resize-observer mock lacks, so all 24 of its
  tests failed to render (from Dec 4, 18:18 UTC).
- #13393 and #12863 both added the teammate runtime bucket to the local
  stack, so the local stack resource tests found it twice (from Dec 4,
  19:44 UTC).
- #13889 made a DM's agent account come from the channel's `channelType`,
  read through `useChannel` with an accessor. The agent screen fixture's
  channel stub took only a string id and kept the old `channel_type` field,
  so its DM header never showed the agent's chip or status line (from Dec 4,
  20:43 UTC).
- #14034 and #14152 added tests that run a workflow script with stand-ins
  first on `PATH`. On CI the dev shell's `BASH_ENV` re-sources its
  environment in the script's shell and puts the real `realpath` and `curl`
  back in front (from Dec 5, 00:22 and 12:23 UTC).
- #14117 keeps one date preset per moment, so the due date picker lists one
  more suggestion than its test expected (from Dec 5, 04:43 UTC).
- #14031 starts items without a team with link sharing off; the import test
  still expected a shared import by a teamless owner to open to a teammate
  (from Dec 5, 18:08 UTC).
- #14053 grew the channels SDK index, and routines, tasks and channels no
  longer fit the routed prompt's 48 KiB cap together, which the attached skill
  budget test relied on (from Dec 5, 19:06 UTC).
- #14127 moved loading states onto one Skeleton library: a collection chip
  reads its entity link's `isLoading`, which the document panel rows test's
  stand-in lacks, and the routine model picker no longer shows a status while
  its roster, availability or model catalog loads (from Dec 6, 01:04 UTC).
- #13437 and #13926 added `email.createAgentMailSnapshot` and
  `email.expectAgentMailboxMail` without classifying them for a run that
  sends nothing (from Dec 5, 21:53 and 23:25 UTC; `main` never reported it,
  as its run stopped at the budget test).
- #14227 added `senderName` to the mail accounts fragment. The sync lane
  catalog fixture and the cache adapter's `MailAccounts` fixture kept the old
  document, and the IMAP dialog's lazy import now loads the GraphQL cache,
  which outlasts the connect test's lookups (from Dec 6, 03:18 UTC).

The workflow hid the extent: the nextest `ci` profile kept fail-fast, so each
failing run stopped at its first failure, after about 2,000 of 31,921 tests;
the Deno and OpenSearch runs ran only after the workspace run passed; and the
browser job skipped its later suites once the sign-up suite failed.

## Fix

Each test follows its PR's intended behaviour; the two workflow script tests
run their script without `BASH_ENV`, and the local stack lists the bucket
once. The `ci` nextest profile sets
`fail-fast = false`, the Deno and OpenSearch runs go on after a failed
workspace run, and each browser suite after the first runs once the job's
setup succeeded, so a run reports every failing test.

While this PR waited, #14303 fixed the Agents sidebar, due date picker,
routine picker, document panel rows, mutation coverage and IMAP connect
tests and the two `senderName` query fixtures on `main`, and #14332 the
signing test, the same way. #11844 described `ReplacedPlannedSession`,
classified `email.expectAgentMailboxMail` as no-send, and made a run that
sends nothing refuse `email.createAgentMailSnapshot` and
`storage.resumeCallRecording`, which this PR had classified as no-send.
#14214 sets the attached skill budget test's budgets from the real
generated docs, so the SDK growing no longer moves it. This
PR keeps `main`'s copies of them.

## How it was found

Reading the failed `Main Tests` runs on `main` job by job, and running the
affected tests locally. `main` kept moving while this PR was open, so it
merged `main` again and repeated that for the new failures; the start of the
budget test failure came from the first `main` run whose Cloud Storage log
names it.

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
- [#11536](https://github.com/macro-inc/macro/pull/11536) and [#11547](https://github.com/macro-inc/macro/pull/11547): the attached skill budget test's fixture drifted with the SDK's size twice before; each picked entities that fit the cap again.
- [#7338](https://github.com/macro-inc/macro/pull/7338) `postmortems/2026/2026-10-01-pr7338-keep-bash-env-from-restoring-ld-library-path-in.md`: `BASH_ENV` re-sourced the dev shell in a nested script and undid what the step had set; the sync service deploy test (#9709) already removes it for its stand-ins.
- [#11893](https://github.com/macro-inc/macro/pull/11893) `postmortems/2026/2026-11-23-pr11893-repair-main-s-web-type-check-test-selection-and.md`: a fixture merged against a provider replaced while it was in review.

Pattern: independently reviewed changes leave test doubles, fixtures and
browser expectations stale on the merged tree, and suites that no longer run
on pull requests first catch them on `main`.

---
pr: 0
title: "fix(changes): hide the changes-ready card once the PR merges or closes"
date: 2026-12-07
area: "changes"
crates:
  - "web"
paths:
  - "apps/web/src/features/changes/agent-session-changes.tsx"
  - "apps/web/src/features/changes/context/changes-context.ts"
  - "apps/web/src/features/changes/core/pull-request.ts"
  - "apps/web/src/features/changes/core/pull-request.test.ts"
  - "apps/web/src/features/changes/primitives/create-changes.test.ts"
  - "apps/web/src/features/changes/primitives/create-changes.ts"
  - "apps/web/src/features/changes/queries/keys.ts"
  - "apps/web/src/features/changes/queries/pull-request-state.test.ts"
  - "apps/web/src/features/changes/queries/pull-request-state.ts"
  - "apps/web/src/features/changes/queries/pull-request-stats.test.ts"
  - "apps/web/src/features/changes/queries/pull-request-stats.ts"
  - "apps/web/src/features/changes/README.md"
  - "apps/web/src/features/changes/tests/mock-context.ts"
  - "apps/web/src/features/changes/views/ChangesControls.tsx"
  - "postmortems/2026/2026-12-07-pr0-hide-the-changes-ready-card-once-the-pr-merges.md"
severity: user-facing
source: written
---

# fix(changes): hide the changes-ready card once the PR merges or closes

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

In a coding agent session, the "Changes ready to review" card kept offering a
review after the session's pull request had been merged on GitHub, while the
header PR chip already showed it as merged.

## Root cause

`ChangesHandoff` decided visibility from the changeset, the pane layout and the
per-changeset dismissal only. `ChangesHost` had no PR state, so the session
adapter dropped the `status` that its GitHub enrichment query already returned,
and the synced `github_pull_request` record's status reached only the header chip.

## Fix

`ChangesHost` gains an optional `pullRequestState`, and the controller's
`handoffVisible` withholds the card while it is `merged` or `closed`. The session
adapter combines GitHub's live state, read through the viewer's linked account, with
the synced record the chip reads: a merge from either is final; otherwise the live
read decides while its latest fetch reports a state, and the synced record when
it fails or reports none, before the last state GitHub reported for the PR. Both are keyed by PR URL, so every agent
kind is covered, and both already refresh on the PR's realtime update.

## How it was found

User report with a screenshot of a merged session still showing the card.

## Prevention

`primitives/create-changes.test.ts` fails if a merged or closed PR leaves the
card offered; `pull-request-stats.test.ts` and `pull-request-state.test.ts` cover
reading the state from both sources, and `core/pull-request.test.ts` combining
them.

## Prior art

[#7151](https://github.com/macro-inc/macro/pull/7151) postmortems/2026/2026-10-08-pr7151-push-pr-updates-through-soup-realtime.md: PR updates are pushed to the client, so a state read from the shared PR queries follows a merge without polling.

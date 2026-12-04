---
pr: 9627
title: "fix(forms): remove the show results option from polls"
date: 2026-11-05
area: "forms"
crates:
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
  - "apps/web/src/features/block-form/components/poll/poll-composer.test.tsx"
  - "apps/web/src/features/block-form/components/poll/poll-composer.tsx"
  - "apps/web/src/features/block-form/context/form-context.tsx"
  - "apps/web/src/features/block-form/queries/form-sources.test.ts"
  - "apps/web/src/features/block-form/queries/form-sources.ts"
  - "apps/web/src/features/block-form/queries/publish-poll.test.ts"
  - "apps/web/src/features/block-form/queries/publish-poll.ts"
  - "apps/web/src/features/block-form/views/form-card-view.test.tsx"
  - "apps/web/src/features/block-form/views/form-card-view.tsx"
  - "apps/web/src/features/block-form/views/share-tab-view.tsx"
  - "apps/web/src/lib/queries/storage/forms.ts"
  - "docs/agent-guide/forms.md"
  - "packages/sdk/src/entities/channels/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(forms): remove the show results option from polls

[#9627](https://github.com/macro-inc/macro/pull/9627), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A form is drawn as a poll only while its results show to respondents, so turning **Show results to respondents** off made a posted poll render as a plain fill-in form in the channel. The option did nothing useful for polls and was asked to be removed.

## Fix

- Remove the checkbox from the `/poll` composer; every poll publishes with `tallyVisible: true`.
- Remove the **Show results to respondents** toggle from the form Share tab. Product call: on non-poll forms it had no visible effect except silently turning a single-choice form into a poll, so it goes for every form.
- Drop the now-unreachable "Only the poll's editors see the counts" card note, the `tallyVisible` metadata patch field, and the tally query's always-true `enabled` argument.
- Update the agent guide and the SDK's poll note (agents no longer offer to hide results).

The backend's `tally_visible` stays: it still authorizes respondents to read the tally and marks a form as a poll. Polls already posted with results off keep rendering as forms and still collect responses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-form/components/poll/poll-composer.test.tsx`
- `apps/web/src/features/block-form/queries/form-sources.test.ts`
- `apps/web/src/features/block-form/queries/publish-poll.test.ts`
- `apps/web/src/features/block-form/views/form-card-view.test.tsx`

## Prior art

_not recorded_

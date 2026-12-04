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
source: enriched
---

# fix(forms): remove the show results option from polls

[#9627](https://github.com/macro-inc/macro/pull/9627), merged 2026-11-05.

## Symptom

Turning off Show results caused a posted poll to render as a regular response form in the channel.

## Root cause

Poll rendering and tally access depended on `tallyVisible`, which the composer exposed as optional.

## Fix

Remove the checkbox and publish polls with `tallyVisible: true`. Remove the related form share toggle and obsolete poll card handling.

## How it was found

_not recorded_

## Prevention

Update `poll-composer.test.tsx`, `publish-poll.test.ts`, `form-sources.test.ts`, and `form-card-view.test.tsx`.

## Prior art

None found.

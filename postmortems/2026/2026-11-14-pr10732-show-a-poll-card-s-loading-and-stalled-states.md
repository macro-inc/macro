---
pr: 10732
title: "fix(forms): show a poll card's loading and stalled states"
date: 2026-11-14
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/definition.ts"
  - "apps/web/src/features/block-form/form-block-loading.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx"
severity: user-facing
source: backfilled
---

# fix(forms): show a poll card's loading and stalled states

[#10732](https://github.com/macro-inc/macro/pull/10732), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

A poll card in a channel message was seen showing its header over an empty
reserved body: no options, no vote buttons, no spinner, nothing to click.

**The root cause of that hang is not confirmed, and this PR does not claim to fix it.**
What is known:

- The poll itself was well formed (one required single-choice question, open,
  tally visible) and its detail, tally, and own-response reads returned
  normally for viewers; the card body mounted for them.
- A poll made the same way through the SDK renders on dev for its owner,
  voted or not, loaded fresh or arriving live in an open channel.
- While the nested form block is suspended, the card shows the generic
  `LoadingBlock`, whose spinner only fades in once a mount effect runs. An
  empty body with no spinner fits a block that stayed suspended while its
  effects did not run, but that has not been reproduced.

## Fix

Make that state visible and diagnosable instead of a silent empty box:

- The form block gets its own loading fallback (`FormBlockLoading`). Inside a
  message card it shows the form body's skeleton, which needs no effect or
  timer to appear; a full form split keeps `LoadingBlock`.
- After ten seconds still loading, the card says "Couldn’t load this form."
  with **Reload**. The fallback shows only while the lazy `form-block` module is
  pending, and a hung module import can't be started again in the same page,
  so an in-card retry would only restart the wait.
- At that point it logs `form.card.stalled` through the Telemetry facade with
  the form id and whether the block's code and the form detail have arrived
  (query status and fetch status), so the next occurrence says what it waited on.
  No personal data.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx`

## Prior art

_not recorded_

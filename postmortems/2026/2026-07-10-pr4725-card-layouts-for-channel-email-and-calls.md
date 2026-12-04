---
pr: 4725
title: "fix(inbox): card layouts for channel, email, and calls"
date: 2026-07-10
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/entity/src/index.ts"
severity: user-facing
source: enriched
---

# fix(inbox): card layouts for channel, email, and calls

[#4725](https://github.com/macro-inc/macro/pull/4725), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`inbox-card-layouts.tsx` updates the channel, email, and call card layouts, including the Markdown preview themes and channel-name formatting. The entity package exports `DraftBadge` for the card changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

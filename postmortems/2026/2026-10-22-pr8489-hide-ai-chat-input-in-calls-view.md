---
pr: 8489
title: "fix(calls): hide AI chat input in Calls view"
date: 2026-10-22
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(calls): hide AI chat input in Calls view

[#8489](https://github.com/macro-inc/macro/pull/8489), merged 2026-10-22.

## Symptom

The desktop AI composer covered the bottom rows of the Calls list.

## Root cause

`SoupView` excluded Search and Home from the composer without excluding Calls.

## Fix

`apps/web/src/features/next-soup/soup-view/soup-view.tsx` excludes the Calls view from desktop `SoupChatInput`. This also covers call detail pages inside that view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

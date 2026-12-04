---
pr: 4111
title: "fix(sidebar): apply inbox account selection on the first click"
date: 2026-06-16
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): apply inbox account selection on the first click

[#4111](https://github.com/macro-inc/macro/pull/4111), merged 2026-06-16.

## Symptom

The first click on a sidebar inbox account could navigate to mail without applying the account filter.

## Root cause

`SoupViewContextProvider` in `soup-view-context.tsx` persisted across content changes, but registered the mail filter only at setup.

## Fix

`SoupViewContextProvider` tracks the visible content in a `createEffect`. It registers and unregisters as the split enters and leaves mail, and registration consumes any queued filter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

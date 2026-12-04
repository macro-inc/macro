---
pr: 5998
title: "fix(inbox): filter default to 'all' instead of 'unread'"
date: 2026-08-27
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(inbox): filter default to 'all' instead of 'unread'

[#5998](https://github.com/macro-inc/macro/pull/5998), merged 2026-08-27.

## Symptom

Soup initially showed unread items when there was no saved read filter.

## Root cause

`soup-view-context.tsx` defaulted the `soup.readFilter` entry state to unread.

## Fix

The entry state's default is now all items. An explicit filter still controls which rows are shown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

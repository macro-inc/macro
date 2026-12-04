---
pr: 3112
title: "fix(soup): show unrolled notifications in soup"
date: 2026-05-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): show unrolled notifications in soup

[#3112](https://github.com/macro-inc/macro/pull/3112), merged 2026-05-06.

## Symptom

Unrolled notifications were missing in Soup's Inbox.

## Root cause

The unrolling condition in `js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` checked the Signal predicate.

## Fix

Check the Inbox predicate in `SoupViewList`. Inbox now activates that notification rendering branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

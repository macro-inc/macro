---
pr: 10273
title: "fix(quick-access): stop rebuilding the people list on every keystroke and page"
date: 2026-11-11
area: "quick-access"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/context/quickAccess/person-list.provider.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
severity: user-facing
source: enriched
---

# fix(quick-access): stop rebuilding the people list on every keystroke and page

[#10273](https://github.com/macro-inc/macro/pull/10273), merged 2026-11-11.

## Symptom

Searching for people in the command menu could repeatedly reload page one and freeze the tab.

## Root cause

`createPersonList` read search and pagination state while Quick Access constructed it inside a memo. Changes rebuilt the contact window and reset the cursor before pagination could advance.

## Fix

Construct the contact directory window under `untrack` in `person-list.ts`. Keep one list instance while the query and cursor change.

## How it was found

_not recorded_

## Prevention

`person-list.provider.test.tsx` verifies that typing keeps the list and pagination advances past page one.

## Prior art

None found.

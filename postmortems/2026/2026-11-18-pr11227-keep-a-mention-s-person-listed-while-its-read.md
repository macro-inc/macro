---
pr: 11227
title: "fix(contacts): keep a mention's person listed while its read starts"
date: 2026-11-18
area: "contacts"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
severity: user-facing
source: backfilled
---

# fix(contacts): keep a mention's person listed while its read starts

[#11227](https://github.com/macro-inc/macro/pull/11227), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In an @ menu, a matching person could disappear for 25 to 110 ms right after the menu listed them. Enter in that gap closed the menu without inserting the mention, so a person mentioned in a reply was not added to Cc. This is the intermittent failure of the browser test "a person mentioned in a reply is added to Cc" (`apps/web/tests/email-e2e/compose-body.spec.ts`).

The person list keeps still-matching rows only while its contact window reports `loading()`, and it takes those rows from its own last output. When the window's debounce caught up with the text, a computation reading the list could see the text settled while the query still held the previous key's pending, not yet fetching, result. `loading()` was false for that one step, so the list dropped its rows, and they stayed dropped until the page landed.

## Fix

- `createContactDirectoryWindow` also reports loading while its enabled query is pending, so `loading()` has no gap between the text settling and the read starting.
- A person-list test reads the rows next to the loading state, as a menu does, and checks that the row is never dropped between the text settling and its read landing. It fails without the fix.
- The web guide states that the window's loading must have no gap.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/person-list.test.tsx`

## Prior art

_not recorded_

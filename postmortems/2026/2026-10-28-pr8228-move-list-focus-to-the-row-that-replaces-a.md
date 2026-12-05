---
pr: 8228
title: "fix(email): move list focus to the row that replaces a removed one"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/create-list-controller.test.ts"
  - "apps/web/src/components/list/create-list-controller.ts"
  - "apps/web/src/components/list/types.ts"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): move list focus to the row that replaces a removed one

[#8228](https://github.com/macro-inc/macro/pull/8228), merged 2026-10-28.

## Symptom

When the focused Mail row disappeared, focus could jump to the first row. Closing a thread could reset list scroll to the top.

## Root cause

The list controller lost the removed row's position, and returning to Mail created a history entry without the saved list state.

## Fix

`create-list-controller.ts` restores focus to the nearest surviving navigable neighbor. The email list retains virtualizer layout, scroll offset, and focus key per split.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/list/create-list-controller.test.ts` covers successor focus after row removal.

## Prior art

None found.

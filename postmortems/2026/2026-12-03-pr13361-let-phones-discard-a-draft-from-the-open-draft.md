---
pr: 13361
title: "fix(email): let phones discard a draft from the open draft and its row"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/features/email-compose/components/mobile-compose-actions.tsx"
  - "apps/web/src/features/email-compose/components/mobile-reply-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): let phones discard a draft from the open draft and its row

[#13361](https://github.com/macro-inc/macro/pull/13361), merged 2026-12-03.

## Symptom

On a phone, an untouched draft opened from Mail's Drafts list had no straightforward discard action.

## Root cause

The mobile composer header omitted discard and the Back sheet offered it only after edits. The row sheet exposed thread trash without draft discard.

## Fix

Add an optional discard control to `mobile-compose-actions.tsx` and expose Discard draft in the mobile row sheet. Use the draft action distinct from moving the thread to Trash.

## How it was found

_not recorded_

## Prevention

Updated `make-discard-draft-action.test.ts` and `createSoupEntityActions.test.ts`.

## Prior art

None found.

---
pr: 13065
title: "fix(email): name the composers' discard and attach buttons"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/compose-toolbar.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/reply-input-close.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
severity: user-facing
source: backfilled
---

# fix(email): name the composers' discard and attach buttons

[#13065](https://github.com/macro-inc/macro/pull/13065), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The icon-only discard ("Delete draft" or "Discard") and Attach buttons in the reply and draft composer toolbars set only a tooltip, so screen readers announced them as just "button". Each now has an `aria-label` matching its tooltip, like the toolbars' other icon-only buttons (Insert image, Format, Create event, the send-time control and Send), which already had names.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/views/compose-toolbar.test.tsx`
- `apps/web/src/features/email-compose/views/reply-input-close.test.tsx`

## Prior art

_not recorded_

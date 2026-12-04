---
pr: 13054
title: "fix(email): show only Retry when saved views fail to load"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/views/email-saved-views.test.tsx"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
severity: user-facing
source: enriched
---

# fix(email): show only Retry when saved views fail to load

[#13054](https://github.com/macro-inc/macro/pull/13054), merged 2026-12-02.

## Symptom

When Mail's saved views failed to load, the sidebar showed both its empty card and a retry action.

## Root cause

`EmailSavedViewRows.empty()` did not check whether the saved views query had failed.

## Fix

`email-saved-views.tsx` requires a successful empty state before showing the card. A failed load shows Retry loading views alone.

## How it was found

An offline desktop reproduction and the new regression both showed the empty card beside Retry.

## Prevention

`apps/web/src/features/email-view/views/email-saved-views.test.tsx` checks that an error shows Retry without the empty card.

## Prior art

None found.

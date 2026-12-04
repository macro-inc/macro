---
pr: 10523
title: "fix(email): center the email list blank state in its pane"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
severity: user-facing
source: enriched
---

# fix(email): center the email list blank state in its pane

[#10523](https://github.com/macro-inc/macro/pull/10523), merged 2026-11-13.

## Symptom

The email list's connect-email and per-tab empty states hugged the sidebar, especially
when the reading pane narrowed the list.

## Root cause

Two `EmailEmptyState` branches used the shared `EmptyStatePanel` default left-aligned
layout.

## Fix

`apps/web/src/features/email-view/components/EmailEmptyState.tsx` passes `centered` to
the connect-email and per-tab fallback panels. Those branches center within the list
pane.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

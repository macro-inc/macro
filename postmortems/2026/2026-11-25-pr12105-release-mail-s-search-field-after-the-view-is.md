---
pr: 12105
title: "fix(email): release Mail's search field after the view is torn down"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(email): release Mail's search field after the view is torn down

[#12105](https://github.com/macro-inc/macro/pull/12105), merged 2026-11-25.

## Symptom

Leaving Mail could throw a null-property error during the split router's commit and leave navigation broken.

## Root cause

The search input's cleanup in the email view wrote a signal during Solid disposal. A later cleanup read invalidated state and reentered the owner being disposed.

## Fix

`email-view-context.tsx` defers release of the search-field registration to a microtask. It clears only the original field, so same-commit remounts keep their new registration.

## How it was found

A regression with the real Mail provider and header reproduced the production exception.

## Prevention

`apps/web/src/features/email-view/email-search-navigation.test.tsx` checks navigation away from Mail.

## Prior art

None found.

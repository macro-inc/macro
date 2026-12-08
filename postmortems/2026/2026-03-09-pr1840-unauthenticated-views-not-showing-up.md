---
pr: 1840
title: "fix: unauthenticated views not showing up"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
severity: user-facing
source: enriched
---

# fix: unauthenticated views not showing up

[#1840](https://github.com/macro-inc/macro/pull/1840), merged 2026-03-09.

## Symptom

Signup, login, and onboarding views did not render for unauthenticated users.

## Root cause

`Layout` wrapped its route children in `Show when={isAuthenticated()}` to delay mounting authenticated list filters.

## Fix

`Layout.tsx` renders the route children without the shared auth gate. `componentRegistry.tsx` adds `withAuth` to defer components that require authenticated user context.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

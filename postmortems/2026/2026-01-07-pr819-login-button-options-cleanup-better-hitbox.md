---
pr: 819
title: "fix(login): login button options cleanup, better hitbox"
date: 2026-01-07
area: "login"
crates: []
paths:
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
severity: user-facing
source: enriched
---

# fix(login): login button options cleanup, better hitbox

[#819](https://github.com/macro-inc/macro/pull/819), merged 2026-01-07.

## Symptom

Clicking some of the visible login option row did not start sign-in.

## Root cause

`LoginOptions` styled outer rows as clickable but placed the click handlers on nested elements.

## Fix

`LoginOptions.tsx` renders the choices through `LoginOption`, which attaches the handler to the full padded row. The icon, label, and surrounding padding share the same click target.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

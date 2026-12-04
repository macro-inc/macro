---
pr: 10512
title: "fix(passwords): use standard loading skeletons"
date: 2026-11-12
area: "passwords"
crates:
  - "web"
paths:
  - "apps/web/src/features/passwords/route-views.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "docs/agent-guide/passwords.md"
severity: user-facing
source: backfilled
---

# fix(passwords): use standard loading skeletons

[#10512](https://github.com/macro-inc/macro/pull/10512), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Passwords showed plain loading text while team and item data loaded.

## Fix

- Reuse the shared view and list skeletons with existing shell sizing and localized status labels.
- Preserve the existing loading gates, errors, empty states, and draft behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

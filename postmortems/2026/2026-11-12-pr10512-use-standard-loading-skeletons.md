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
source: enriched
---

# fix(passwords): use standard loading skeletons

[#10512](https://github.com/macro-inc/macro/pull/10512), merged 2026-11-12.

## Symptom

The Passwords view showed plain loading text while team and item data loaded.

## Root cause

_not recorded_

## Fix

Use the shared view and list skeletons while keeping the existing view dimensions and localized status labels. Preserve loading gates and draft handling as described in the PR body.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

None found.

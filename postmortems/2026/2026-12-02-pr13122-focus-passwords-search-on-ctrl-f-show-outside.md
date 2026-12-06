---
pr: 13122
title: "fix(search): focus Passwords search on Ctrl+F, show outside queries"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/features/passwords/views/vault-search.test.tsx"
  - "apps/web/src/features/passwords/views/vault-search.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
severity: user-facing
source: enriched
---

# fix(search): focus Passwords search on Ctrl+F, show outside queries

[#13122](https://github.com/macro-inc/macro/pull/13122), merged 2026-12-02.

## Symptom

Ctrl or Cmd+F did not focus search in Passwords. A list search set externally could also stay collapsed while filtering.

## Root cause

The vault had no registered focus shortcut, and `ListHeaderSearch` only expanded for an initial query.

## Fix

Register focus and the shortcut in `vault-search.tsx`. Expand `ListHeaderSearch` when the external value becomes nonblank.

## How it was found

_not recorded_

## Prevention

Added shortcut and external-query cases in `vault-search.test.tsx` and `ListHeader.test.tsx`.

## Prior art

None found.

---
pr: 13148
title: "fix(settings): offer Disconnect on a GitHub link that needs reauthorization"
date: 2026-12-02
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/github-item.test.tsx"
  - "apps/web/src/features/settings/connections/integration-items.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(settings): offer Disconnect on a GitHub link that needs reauthorization

[#13148](https://github.com/macro-inc/macro/pull/13148), merged 2026-12-02.

## Symptom

A user could neither reconnect nor remove a GitHub integration after the stored account was deleted.

## Root cause

The needs-reauth Settings state offered only Reconnect, while the callback refused a different account until the existing link had been disconnected.

## Fix

`integration-items.tsx` offers Disconnect in the needs-reauth row alongside Reconnect. Removing the stale link lets the user connect another account.

## How it was found

Production status traces showed HTTP 428 with `token_check=rejected`, and the callback returned 409 for a different account.

## Prevention

`apps/web/src/features/settings/connections/github-item.test.tsx` checks Disconnect in the needs-reauth state.

## Prior art

- [#8359](https://github.com/macro-inc/macro/pull/8359): Addressed recovery for stale GitHub grants while preserving links.

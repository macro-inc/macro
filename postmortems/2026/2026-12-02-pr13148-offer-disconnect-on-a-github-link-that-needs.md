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
source: backfilled
---

# fix(settings): offer Disconnect on a GitHub link that needs reauthorization

[#13148](https://github.com/macro-inc/macro/pull/13148), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A user whose linked GitHub account was deleted could neither reconnect nor remove the link.

## Fix

The Settings GitHub row now shows a menu with Disconnect next to Reconnect when the link needs reauthorization; reconnecting as a different account is refused until the old link is removed.

## How it was found

_not recorded_

## Prevention

Added a test that opens the row's menu in the needs-reauth state and checks Disconnect removes the GitHub connector. `just check`, the settings/connections vitest suite and i18n tests pass. No browser check was done.

## Prior art

_not recorded_

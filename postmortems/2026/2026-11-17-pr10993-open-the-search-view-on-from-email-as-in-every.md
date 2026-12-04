---
pr: 10993
title: "fix(email): open the Search view on / from Email, as in every other view"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.ts"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(email): open the Search view on / from Email, as in every other view

[#10993](https://github.com/macro-inc/macro/pull/10993), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email bound `/` to its own search field, and with a thread or a new email open it returned to the list first to focus that field, so in Email `/` did what Cmd/Ctrl+F does while everywhere else it opens the app's Search view. Email now binds only Cmd/Ctrl+F (unchanged: the list header's field while the list is on screen, the browser's find otherwise), and `/` reaches the sidebar's Search view in every Email state, with or without the reading pane or the wide search field; `/` typed in a field or composer still types a slash. The settings shortcut list and the Email and navigation guides no longer describe `/` as Email search.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx`

## Prior art

_not recorded_

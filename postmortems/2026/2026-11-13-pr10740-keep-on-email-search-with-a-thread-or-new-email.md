---
pr: 10740
title: "fix(email): keep / on email search with a thread or new email open"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-search-hotkeys.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep / on email search with a thread or new email open

[#10740](https://github.com/macro-inc/macro/pull/10740), merged 2026-11-13.

## Symptom

Pressing slash with an email thread or new message open could leave Email and open global Search.

## Root cause

The slash binding lived in `EmailHeader.tsx`, which unmounted when the thread or composer replaced the list.

## Fix

Register search hotkeys across the desktop Email view and focus the list search when available. Otherwise slash opens or focuses Email's sidebar search, while Command-F can still reach browser Find from the thread or draft.

## How it was found

_not recorded_

## Prevention

Add mounted and unmounted list search cases in `features/email-view/use-email-search-hotkeys.test.tsx`.

## Prior art

None found.

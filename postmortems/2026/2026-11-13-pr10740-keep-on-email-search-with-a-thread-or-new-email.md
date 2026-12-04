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
source: backfilled
---

# fix(email): keep / on email search with a thread or new email open

[#10740](https://github.com/macro-inc/macro/pull/10740), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In Email, `/` was registered by the list header, so it only existed while the list was on screen. With a thread or a new email in the list's place the header unmounts, nothing in the split scope answers the key, and `/` falls through to the app sidebar's global shortcut, which opens the Search view.

`/` is now registered once for the whole desktop view. It focuses the list header's search field while that is mounted, and otherwise opens the search field in Email's own sidebar, showing a hidden sidebar first. That is how the Agents and Channels sidebars already own their search shortcut; no priority rule in the hotkey system changes, the Email command is simply present on the split scope for as long as Email is.

Cmd+F behaves as before: it focuses the list header's search field while the list is on screen, and with a thread, a reply, or a new email in the list's place it is not handled, so the browser's find still works there.

Left out on purpose: `/` still opens the Search view while a menu is open or while another split is active, and typing in the sidebar's search field with a thread open still leaves the thread on screen instead of showing results. Other views with their own search field (Tasks, Drive, Projects, Agents, Chat) bind only Cmd+F, so `/` opens the Search view there as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/use-email-search-hotkeys.test.tsx`

## Prior art

_not recorded_

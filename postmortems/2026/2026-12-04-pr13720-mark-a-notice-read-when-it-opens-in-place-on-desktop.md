---
pr: 13720
title: "fix(notifications): mark a notice read when it opens in place on desktop"
date: 2026-12-04
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/browser-test/crm-sharing-notice.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
  - "postmortems/2026/2026-12-04-pr13720-mark-a-notice-read-when-it-opens-in-place-on-desktop.md"
severity: user-facing
source: written
---

# fix(notifications): mark a notice read when it opens in place on desktop

[#13720](https://github.com/macro-inc/macro/pull/13720), merged 2026-12-04.

## Symptom

On desktop, opening a CRM email sharing notice from Notifications (a click, Enter or **Open**) went to Settings → CRM but left the notice unread: its dot stayed and its notifications stayed unseen. A tap on a phone marked it read.

## Root cause

`preview` in `notifications-view.tsx` opens a row in place when it has no inline preview (a team or runtime row), and that branch called `onOpen` without `markSeen`. The phone and new-split opens call `markSeen` first, and the entity openers these rows use (Settings, Passwords) have no read marker of their own, so nothing else cleared the row.

## Fix

The no-preview branch marks the row seen before it opens it, as the phone and new-split opens do. It covers every row that has no inline preview: CRM email sharing notices, vault access requests and a runtime's access notices.

## How it was found

A dev walk of an admin's stop of a teammate's CRM email sharing, checking the teammate's notice on desktop and phone.

## Prevention

`crm-sharing-notice.browser.e2e.ts` opens the fixture's CRM sharing row by click, Enter and **Open** and checks the feed was asked to mark it seen; all three fail without the fix.

## Prior art

- [#10232](https://github.com/macro-inc/macro/pull/10232) postmortems/2026/2026-11-10-pr10232-show-machine-access-requests-in-the-inbox-home.md: added runtime access rows that open through this same no-preview branch, which never marked rows seen.

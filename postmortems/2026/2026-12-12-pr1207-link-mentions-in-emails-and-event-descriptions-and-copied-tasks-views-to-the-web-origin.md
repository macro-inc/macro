---
pr: 1207
title: "fix(desktop): link mentions in emails and event descriptions, and copied Tasks views, to the web origin"
date: 2026-12-12
area: "desktop"
crates: []
paths:
  - "apps/web/src/features/tasks-view/views/saved-view-link.test.ts"
  - "apps/web/src/features/tasks-view/views/saved-view-link.ts"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertBookingLinkMentionsToLinks.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertDocumentMentionsToLinks.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertDocumentMentionsToLinks.ts"
severity: user-facing
source: written
---

# fix(desktop): link mentions in emails and event descriptions, and copied Tasks views, to the web origin

[#1207](https://github.com/macro-inc/macro-internal/pull/1207).

## Symptom

From the desktop (and mobile) app, Macro mentions in sent emails and calendar
event descriptions, and copied Tasks saved-view links, pointed at
`tauri://localhost`, so recipients could not open them.

## Root cause

`convertDocumentMentionsToLinks` and `copySavedViewLink` built links that leave
the app from `window.location.origin`, which is the Tauri app's own origin.

## Fix

Both use `getWebOrigin()`, which returns the hosted web origin under Tauri and
`window.location.origin` elsewhere. The saved-view URL moved into
`savedViewLink` so it can be tested.

## How it was found

A user bug report, then code reading.

## Prevention

Unit tests with Tauri mocked on assert both links use the web origin. Links
meant for someone outside the app must use `getWebOrigin()`.

## Prior art

[#1123](https://github.com/macro-inc/macro/pull/1123) (fix(mobile): fix url
link sharing + deep linking) and
[#1769](https://github.com/macro-inc/macro/pull/1769) (fix[mobile]: channel
message links) fixed the same `tauri://localhost` leak in shared and channel
links with `getWebOrigin`; these two call sites were missed.

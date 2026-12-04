---
pr: 11965
title: "fix(notifications): press the row, not the link, in notification previews"
date: 2026-11-24
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/extractors-notification/notification-content.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/preview-links.browser.e2e.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/preview-links.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/components/notification-row.test.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-stack-item.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): press the row, not the link, in notification previews

[#11965](https://github.com/macro-inc/macro/pull/11965), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

A URL in a notification's preview text was a live link. Clicking or tapping it opened the URL instead of the notification, and a Cmd-click or middle click opened a browser tab. Task: https://macro.com/app/task/01a2098a-ea49-765d-99a9-7dad46c9aaf8

## Fix

- Every `StaticMarkdown` that renders notification preview text now passes `inert`, the same treatment channel list previews already get. That covers:
  - Notifications inbox rows (who, what and body) and stack items.
  - `NotificationContent`, which list rows' notification stacks use.
  - Touch Home's `InboxCardLayout` cards. `CardMarkdownLine` and `CardClampedMarkdown` are now always inert, and so is the agent session card's preview.
- Inert content is skipped when the browser works out what was clicked. A click, tap, Cmd-click or middle click on a link lands on the row, which opens or previews the notification as any other click does. Tab skips the links. Assistive technology still reads the text once, through `StaticMarkdown`'s visually hidden copy.
- Links keep their link color, matching channel previews. The link hover card no longer appears in these previews.
- `DocumentMentionPill` sits outside the markdown and stays clickable. It opens the notification itself, not a URL.
- Browser regressions:
  - `notifications-inbox/browser-test/preview-links.browser.e2e.ts` clicks, Cmd-clicks, middle-clicks and taps a link in a row and in an unfolded stack.
  - `next-soup/soup-view/views/inbox/browser-test/preview-links.browser.e2e.ts` taps a link in a Home comment card.
  - Their fixtures add the link rows only under `?links`, so the other tests are unchanged.
- `notification-row.test.tsx` reads the on-screen copy, because the hidden copy repeats the text.
- `apps/web/AGENTS.md` and `docs/agent-guide/notifications.md` describe the behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/preview-links.browser.e2e.ts`
- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/preview-links.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/components/notification-row.test.tsx`

## Prior art

_not recorded_

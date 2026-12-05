---
pr: 6924
title: "fix(notifications): name agent comment senders and scroll to Discussion targets"
date: 2026-09-24
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.test.tsx"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-description.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-sender-icon.tsx"
  - "apps/web/src/features/entity/tests/notification-agent-sender.test.tsx"
  - "apps/web/src/features/inbox-view/components/HomeListEntity.tsx"
  - "apps/web/src/features/inbox-view/components/home-press.test.tsx"
  - "apps/web/src/features/inbox-view/inbox-view-context.test.tsx"
  - "apps/web/src/features/inbox-view/inbox-view-context.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/notifications/notification-sender.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.ts"
severity: user-facing
source: enriched
---

# fix(notifications): name agent comment senders and scroll to Discussion targets

[#6924](https://github.com/macro-inc/macro/pull/6924), merged 2026-09-24.

## Symptom

Agent comment notifications omitted the sender name or avatar. Discussion links could highlight without scrolling, and clicking the same inbox preview again did not repeat navigation.

## Root cause

Notification renderers relied on `sender_id`, which is absent for agent comments. The existing reply scroller required a channel scroll container. Preview navigation was keyed to selection alone.

## Fix

Resolve agent names and avatars from comment metadata in `notification-sender.ts`. Add a rendered-target scroller for document discussions and pass an explicit repeat-navigation count from the inbox context to `PreviewPanel`.

## How it was found

_not recorded_

## Prevention

Add coverage in `PreviewPanel.test.tsx`, `MessageDocumentDiscussion.test.tsx`, `inbox-view-context.test.tsx`, and `scroll-to-rendered-target.test.ts`.

## Prior art

- [#6869](https://github.com/macro-inc/macro/pull/6869): Earlier comment-notification work followed up by these fixes.
- [#6917](https://github.com/macro-inc/macro/pull/6917): Earlier comment-notification work followed up by these fixes.

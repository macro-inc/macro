---
pr: 285
title: "fix(notifications): improve browser notifications + parse out m tags"
date: 2025-11-21
area: "notifications"
crates: []
paths:
  - "js/app/packages/lexical-core/index.ts"
  - "js/app/packages/lexical-core/utils/mentions.ts"
  - "js/app/packages/notifications/components/Playground.tsx"
  - "js/app/packages/notifications/notification-preview.ts"
severity: user-facing
source: enriched
---

# fix(notifications): improve browser notifications + parse out m tags

[#285](https://github.com/macro-inc/macro/pull/285), merged 2025-11-21.

## Symptom

Browser notification previews could show raw mention tags instead of readable text.

## Root cause

Notification content was carried as message markdown containing serialized mention nodes. The channel notification extractors also produced a visible channel target for direct messages.

## Fix

The lexical utility `markdownToPlainText` in `utils/mentions.ts` extracts readable text from serialized mention nodes. `notification-preview.ts` carries the event type and hides the channel target for direct-message mentions, messages, and replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

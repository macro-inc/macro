---
pr: 3248
title: "fix(email): add @mention'd users to CC in reply and compose"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/util/mentionToCc.ts"
  - "js/app/packages/core/component/LexicalMarkdown/utils/mentionsUtils.ts"
severity: user-facing
source: backfilled
---

# fix(email): add @mention'd users to CC in reply and compose

[#3248](https://github.com/macro-inc/macro/pull/3248), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Mentioning a user in the email composer is supposed to add them to CC. It was silently broken in two ways:

**Reply (`BaseInput.tsx`)** — `handleUserMention` parsed `mention.mentions[0]` as a `name|email` string (`.split('|')[1]`), but the producer in `mentionsUtils.ts` populates `mentions: [user.id]` — a bare user-ID UUID. The split returned `undefined`, the "already in to/cc" checks didn't match anything, and the CC fallback added a malformed recipient with no email.

**Compose (`ComposeBody.tsx`)** — `<MarkdownTextarea>` was rendered without `onUserMention` at all. Even after wiring it up, `handleUserMention` short-circuited because the new-message Compose flow mounts as a registered split-layout component (`componentRegistry.tsx:279`), outside any `<BlockContext.Provider>`, so `useMaybeBlockId()` returned `undefined`. The outer `if (blockId)` gate suppressed the callback entirely.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

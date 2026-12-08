---
pr: 13793
title: "fix(dynamic-ui): show channel messages in item lists instead of Can't be shown here"
date: 2026-12-04
area: "dynamic-ui"
crates:
  - "dynamic_ui"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-channel/utils/link.ts"
  - "apps/web/src/features/dynamic-ui/browser-test/main.tsx"
  - "apps/web/src/features/dynamic-ui/browser-test/messages.browser.e2e.ts"
  - "apps/web/src/features/dynamic-ui/browser-test/messages.tsx"
  - "apps/web/src/features/dynamic-ui/browser-test/vite.config.ts"
  - "apps/web/src/features/dynamic-ui/core/message-row.test.ts"
  - "apps/web/src/features/dynamic-ui/core/message-row.ts"
  - "apps/web/src/features/dynamic-ui/core/preview-entity.test.ts"
  - "apps/web/src/features/dynamic-ui/core/preview-entity.ts"
  - "apps/web/src/features/dynamic-ui/widgets/ChannelMessageRow.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.test.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/PlainRow.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "crates/ai/sessions/dynamic_ui/AGENTS.md"
  - "crates/ai/sessions/dynamic_ui/src/decode.rs"
  - "crates/ai/sessions/dynamic_ui/src/test.rs"
severity: user-facing
source: written
---

# fix(dynamic-ui): show channel messages in item lists instead of Can't be shown here

[#13793](https://github.com/macro-inc/macro/pull/13793), merged 2026-12-04.

## Symptom

An agent that presented a person's channel messages as `list` widgets showed every row as "Channel message / Can't be shown here", with no author, words or link.

## Root cause

The view schema accepts `channel_message` and `channel_thread` refs (with `channelId`) in an items list, but `List.tsx` resolves refs only through Soup, which cannot filter messages by id, and then the by-id reference card, which has no message kind. Every message ref fell through to the unavailable row.

## Fix

Items lists load message and thread refs through their channel's preview (`previewEntity`, the path timelines use) in a new `ChannelMessageRow`: author, the message's words as inert one-line Markdown, channel and date, opening the channel at the message and inside its thread for a reply. Opening a referenced message is shared with mention chips (`openReferencedChannelMessage`). The view decoder now requires `channelId` on a list's message refs too.

## How it was found

A screenshot of an agent's grouped list of replies, every row unavailable. The session's stored `PresentView` call held six `list` widgets of `channel_message` refs, each with its `channelId`, so the refs were valid and the web dispatch was at fault.

Known limits left as they were: message rows, like every ref Soup does not return, list after Soup's rows and outside `groupBy` groups; each row reads its message separately, as timelines do; a `channel_thread` ref opens the channel at its root, as in timelines.

## Prevention

`List.test.tsx` renders an items list of a message ref and fails without the dispatch; `core/preview-entity.test.ts` covers `messageTarget`; `core/message-row.test.ts` covers the row's states; `browser-test/messages.browser.e2e.ts` renders the real `ChannelMessageRowView` in every state on desktop and phone; `crates/ai/sessions/dynamic_ui/src/test.rs` covers the list validation. A new ref kind the schema accepts needs a row in every widget that shows refs (List, Timeline, Cards).

## Prior art

- [#13245](https://github.com/macro-inc/macro/pull/13245): the same root cause for timelines; fixed there only. This change reuses its `preview-entity.ts`.
- [#10765](https://github.com/macro-inc/macro/pull/10765): databases in item lists fell to the same unavailable row; added the per-ref by-id path this change extends.

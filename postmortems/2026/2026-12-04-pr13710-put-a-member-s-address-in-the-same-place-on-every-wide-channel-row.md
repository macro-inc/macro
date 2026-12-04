---
pr: 13710
title: "fix(search): put a member's address in the same place on every wide channel row"
date: 2026-12-04
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/browser-test/member-address.html"
  - "apps/web/src/features/entity/browser-test/member-address.tsx"
  - "apps/web/src/features/entity/browser-test/member-address.browser.e2e.ts"
  - "apps/web/src/features/entity/AGENTS.md"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13710-put-a-member-s-address-in-the-same-place-on-every-wide-channel-row.md"
severity: user-facing
source: written
---

# fix(search): put a member's address in the same place on every wide channel row

[#13710](https://github.com/macro-inc/macro/pull/13710), merged 2026-12-04.

## Symptom

Searching an email address in Search on a computer listed the channels that person is in with the address beside each name, but not in one place: channels showing their latest message had it in a column after the name, and channels without one had it right after the name text.

## Root cause

[#13616](https://github.com/macro-inc/macro/pull/13616) moved the address out of the 10rem name column into its own slot, because the column cut it off, but only in `ChannelWideContent`'s latest-message branch. Its fallback, for a channel with no latest message or one showing notifications, still drew `Entity.Title` with the address inline. The preview and dev checks measured that each address showed in full, not where it sat.

## Fix

`ChannelWideContent` uses the name column and the address slot whenever the row has a latest message to show or an address, and adds the message only when there is one. Rows with neither keep the full-width name.

## How it was found

The dev check screenshot of #13616 with "more chats" opened showed both placements in one list.

## Prevention

`member-address.browser.e2e.ts` renders real `ListEntity` rows for channels with and without a latest message in a wide and a narrow list, and checks the wide addresses start at the same x and show in full; it fails on the previous row (three positions). The agent guide says every wide channel row puts the address in that slot.

## Prior art

- [#13616](https://github.com/macro-inc/macro/pull/13616) (`postmortems/2026/2026-12-04-pr13616-show-a-member-s-address-beside-a-channel-s-name.md`): introduced the slot for one row shape only; a row label needs the same place on every shape of row in the list.
- [#3287](https://github.com/macro-inc/macro/pull/3287) (`postmortems/2026/2026-05-15-pr3287-soup-record-row-alignment.md`): call rows misaligned because trailing controls had no fixed slot; reserve the slot on every row.
- [#2419](https://github.com/macro-inc/macro/pull/2419) (`postmortems/2026/2026-04-07-pr2419-soup-channel-message-alignment.md`): channel message titles misaligned when the title could shrink; keep the title column at its width.

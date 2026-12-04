---
pr: 7486
title: "fix(mentions): offer a teammate in channel composers hosted outside a block"
date: 2026-10-05
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
severity: user-facing
source: backfilled
---

# fix(mentions): offer a teammate in channel composers hosted outside a block

[#7486](https://github.com/macro-inc/macro/pull/7486), merged 2026-10-05.

## Symptom

`@here` disappeared from the channel mention menu ("a teammate has been nuked"). Typing `@` in a channel showed only People / Documents / Channels / Dates, `@here` returned "No results", and a hand-typed `@here` was sent as plain text.

## Root cause

`useUsersMention` only produced the `here` group when `isChannelBlock && blockId`, where `blockId` came from `useMaybeBlockId()`. Since the channels view (`/channels/:id`, now the default host after the split-router switch) mounts a conversation through `ChannelDetail` rather than the block system, there is no `BlockContext` there and `blockId` is `undefined`, so the group was dropped even though the editor was configured with `block: 'channel'`.

## Fix

Group mentions are an editor configuration (`createConfiguredMessageEditor` sets `block: 'channel'` only for composers that post to a channel), so gate on that alone and drop the `blockId` option. Comment/discussion/call composers pass a non-channel `parent` and are unaffected. No backend change: the server already accepts `group:here` on channels and resolves it to the current members.

## How it was found

_not recorded_

## Prevention

- `bun run test src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu` — 41 passing, including two new `useUsersMention` cases (offers `@here` for channel composers without a block context; keeps it out of non-channel composers).
- `just check` passes (biome, ast-grep; oxlint complexity warning on `MentionsMenuInner` is pre-existing).
- Local Cursor Cloud stack, channels view: `@` now shows a "People & Groups" section with `@here`; `@her` filters to it; selecting it inserts the chip and the POST succeeds and renders the mention.
- Full `tsc` type-check could not complete in this VM (node OOM at 15 GB with the stack running); vitest compiled the changed modules.

[a teammate offered after typing a teammate in the channels view](https://cursor.com/agents/bc-6222227b-b27e-4d78-9b6e-8b5a84af6e99/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fhere-menu-typed.png)
[Sent message rendering the a teammate chip](https://cursor.com/agents/bc-6222227b-b27e-4d78-9b6e-8b5a84af6e99/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fhere-sent.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-6222227b-b27e-4d78-9b6e-8b5a84af6e99?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-6222227b-b27e-4d78-9b6e-8b5a84af6e99&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

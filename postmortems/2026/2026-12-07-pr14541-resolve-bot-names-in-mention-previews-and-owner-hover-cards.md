---
pr: 14541
title: "fix(mentions): resolve bot names in mention previews and owner hover cards"
date: 2026-12-07
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/DocumentTitleHoverCard.tsx"
  - "apps/web/src/features/entity/owner/owner-display.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/PreviewAuthorName.tsx"
  - "apps/web/src/lib/core/component/preview-author.test.ts"
  - "apps/web/src/lib/core/component/preview-author.ts"
severity: user-facing
source: written
---

# fix(mentions): resolve bot names in mention previews and owner hover cards

[#14541](https://github.com/macro-inc/macro/pull/14541), merged 2026-12-07.

## Symptom

Hovering a mention chip for a bot-authored channel message or thread showed the raw `bot|<uuid>` principal in the preview card byline instead of the bot's display name. Embedded document cards and document title hover cards also showed raw `bot|<uuid>` strings for bot-owned items.

## Root cause

`DocumentPreview.tsx`, `DocumentCard.tsx`, and `DocumentTitleHoverCard.tsx` resolved byline authors with `getDisplayName(tryMacroId(owner)) || owner.replace('macro|', '')` (or `|| owner`). Because `tryMacroId` only accepts `macro|` principals, any `bot|<uuid>` message sender or item owner missed `getDisplayName` and fell through to rendering the raw principal string, ignoring `messageContext.sender`, `useLiveBotSender`, and `useBotProfile`.

## Fix

Added a pure `resolvePreviewAuthor` helper and shared `PreviewAuthorName` component that resolve channel message senders (including guests, imported authors, MCP `triggered_via`, first-party bots, and team bots via `useLiveBotSender`) and item owners (bots via `useBotProfile`, teams via `useUserTeamsQuery`, users, and plain email preview senders) without ever falling back to a raw `bot|<uuid>` or `guest|<id>` principal. Wired `DocumentPreview.tsx` and `DocumentCard.tsx` to `PreviewAuthorName`, and switched `DocumentTitleHoverCard.tsx` to `OwnerLabel` with a matching `iconSize="md"` option.

## How it was found

User report of raw `bot|<uuid>` strings appearing in channel thread mention hover previews, followed by auditing sibling preview and owner hover card call sites.

## Prevention

Added unit tests in `apps/web/src/lib/core/component/preview-author.test.ts` covering team-bot messages, MCP `triggered_via`, first-party bots, malformed `bot|...` principals, guests, imported authors, bot/team owners, and plain email senders.

## Prior art

- [#7277](https://github.com/macro-inc/macro/pull/7277): introduced `OwnerLabel`, `parseOwner`, and `useBotProfile` to replace raw bot and team owner IDs, but did not cover mention preview cards, embedded document cards, or `DocumentTitleHoverCard`.
- [#10044](https://github.com/macro-inc/macro/pull/10044): added `useLiveBotSender` and live bot profile sync across channel messages and user mentions, leaving `DocumentPreview`'s message context byline on raw `sender_id`.
- [#7295](https://github.com/macro-inc/macro/pull/7295): fixed bot reply senders in Home rows by reading bot display names instead of falling back to user-only `sender_id` resolution.
- [#9151](https://github.com/macro-inc/macro/pull/9151): fixed bot sender names in browser notifications for the same reason.
- Pattern: UI surfaces that resolve principals only with `tryMacroId` silently fall back to raw IDs or placeholders whenever bots author messages or own entities.

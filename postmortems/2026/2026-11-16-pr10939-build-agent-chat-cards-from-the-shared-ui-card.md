---
pr: 10939
title: "fix(agent-cards): build agent chat cards from the shared ui Card"
date: 2026-11-16
area: "agent-cards"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/features/agent-cards/components/agenda.tsx"
  - "apps/web/src/features/agent-cards/components/collection.tsx"
  - "apps/web/src/features/agent-cards/components/event-card.tsx"
  - "apps/web/src/features/agent-cards/components/kit/card.tsx"
  - "apps/web/src/features/agent-cards/components/kit/parts.tsx"
  - "apps/web/src/features/agent-cards/components/reference-card.tsx"
  - "apps/web/src/features/agent-cards/components/routine-card.tsx"
  - "apps/web/src/features/agent-cards/components/tags-card.tsx"
  - "apps/web/src/features/agent-cards/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/FailureNoticeCard.tsx"
  - "apps/web/src/features/block-agent/ui/ToolApprovalCard.tsx"
severity: user-facing
source: backfilled
---

# fix(agent-cards): build agent chat cards from the shared ui Card

[#10939](https://github.com/macro-inc/macro/pull/10939), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The cards agent tool calls render in an agent chat (Agenda, event, item, routine, tags, collection, and the dynamic-ui widgets built on them) drew their own frame: a `bg-panel` box with its own border, hand-built tiles and pills, and a primary button. They did not look like the app's other cards in light or dark. The tool approval and failure notice cards in the same chat did the same.

## Fix

- `features/agent-cards/components/kit/card.tsx`: the kit's `Card` is now the `@ui` `Card`, `variant="filled" depth={3}` as the routine and For you cards are. `CardBody` and `CardFooter` sit on `Card.Body` and `Card.Footer`; counts use `Card.Metadata`. The kit keeps its width presets, fixed heights with the fade and the "N more below / Show all N" count, the muted and selected states, and `data-agent-card`. A card with `onOpen` opens from anywhere through a covering button, which is only used on cards with no other controls. `CardHeader`, `CardSingle`'s tile slot and the header `tile`/`trailing` props are replaced by composing `Card.Header` with an `Item` (`Item.Media`, `Card.Title`, `Card.Description`, `Item.Actions`).
- `kit/parts.tsx`: `Tile`, `CardPill`, `CardBadge`, `Well` and the tone palette are gone. `DateTile` is an `Item.Media` with a muted month; `CardRow` is a small `Item`; `CardGroupHeader` is `Card.Metadata`.
- Agenda, event, reference, routine, tags and collection cards, and the agent-cards gallery, compose those parts. Status pills are `Badge`s; tag pills are secondary badges so they read on the filled card. The routine card's Run now is secondary and Open is ghost, so no primary pill sits in a chat. The dynamic-ui widgets render these cards and needed no change.
- `features/block-agent/ui/ToolApprovalCard.tsx`, `FailureNoticeCard.tsx`: the same `@ui` Card with an `Item` header and a borderless footer; Approve is secondary and Always allow ghost, and the icons sit in a neutral `Item.Media` (the failure icon keeps its failure ink).
- `.agents/rules/web/design-system.md`: a row naming the `@ui` Card and its parts as the frame for a card in a page or chat.

Before/after screenshots of every card kind, in light and dark, at desktop and phone width, including the cards inside an agent answer in the real transcript: https://solaris.tail913c08.ts.net:28749/proofs/agents-tool-cards/

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

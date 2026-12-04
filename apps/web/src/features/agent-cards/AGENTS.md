# Agent cards

## What it is

The cards agents show: in agent chats and dynamic UI (`ItemCard`, agendas,
collections, tags) and in channel and DM messages (`MessageEntityCard`, routed
from `<m-document-card>`; walkthrough in `docs/agent-guide/channels.md`,
"Entity cards in messages"). Gallery: `debug/Gallery.tsx`.

## Start here

- `components/kit/card.tsx`: the one frame. `Card` (`width`, `height`,
  `placement: 'chat' | 'message'`, `muted`, `selected`, `onOpen`, `busy`)
  holds, in order, `CardHeader` (`media`, `title`, `kind`, `meta`,
  `trailing`; one line each) or `CardSingle`, `CardBody`, actions,
  `CardStatusLine` (one line: `Answered by Ada · 2m ago`) and `CardFooter`.
  A card with `onOpen` is one big button and holds no other controls.
- `card-actions.tsx`: `CardActions({ actions: CardAction[], title })`, the
  device entry: one row on desktop (first action `secondary`, the rest
  `ghost`, `components/kit/actions.tsx`), and on a phone the first action
  plus a `More actions` sheet (`views/mobile/card-actions.tsx`).
  `CardAction` is `{ id, label, onSelect, disabled? }`; `id` lands in
  `data-card-action` for tests.
- An entity card is a request card with no ask: build a request card from
  these parts and keep its ask, answer and state outside the frame.
- `core/message-card-route.ts`: `blockName` → card. `views/message-card.tsx`
  draws each route; `lib/core/.../decorator/DocumentCard.tsx` and
  `StaticMarkdown` call it only in a sent message under the channel host.
- `context/message-cards.tsx`: what a conversation lends its cards (agent
  mail snapshots, the DM's teammate, its composer). `Channel` mounts
  `ChannelMessageCardsProvider` (`views/channel-message-cards.tsx`); a card
  outside it throws.

## Gotchas

- Email cards never grant channel access: they are not message references
  (only form and database cards are), and nothing here calls a sharing API.
  The backend decides who sees a thread.
- Agent mail cards are snapshots: no live fetch of the message, and
  `queries/agent-mail.ts` reads them through an injected `AgentMailFetch`
  (`fetchWithToken` against the email service in the app, a fake in the
  fixture). Not found and forbidden read as `unavailable`, not as errors.
- Link unfurls in messages stay hover-only; do not add inline unfurls here.
- Reply and Forward on an email thread card wait for an entry point into the
  thread's composer; the card offers Open.

## Checks

- `bun run test src/features/agent-cards` (from `apps/web`)
- `bunx playwright test --config src/features/agent-cards/browser-test/playwright.config.ts`
  (`AGENT_CARDS_SCREENSHOT_DIR` keeps a PNG per card and state)

# Agent cards

The cards agents show: in agent chats and dynamic UI (`ItemCard`, agendas,
collections, tags) and in channel and DM messages (`MessageEntityCard`, routed
from `<m-document-card>`; see `docs/agent-guide/channels.md`). Gallery:
`debug/Gallery.tsx`.

## Start here

- `components/kit/card.tsx`: the one frame. `Card` holds, in order,
  `CardHeader` (one line per slot) or `CardSingle`, `CardBody`, actions,
  `CardStatusLine` (one line) and `CardFooter`. A card with `onOpen` is one big
  button and holds no other controls.
- `card-actions.tsx`: `CardActions`, the device entry: one row on desktop; on a
  phone the first action plus a `More actions` sheet. An action's `id` lands in
  `data-card-action` for tests.
- `core/message-card-route.ts`: `blockName` → card; `views/message-card.tsx`
  draws each route. `DocumentCard.tsx` and `StaticMarkdown` call it only in a
  sent message under the channel host.
- `context/message-cards.tsx`: what a conversation lends its cards. `Channel`
  mounts `ChannelMessageCardsProvider`; a card outside it throws.

## Gotchas

- An entity card is a request card with no ask: build request cards from these
  parts and keep the ask, answer and state outside the frame.
- Email cards never grant channel access: they are not message references
  (only form and database cards are), and nothing here calls a sharing API.
- Agent mail cards are snapshots, read through an injected `AgentMailFetch`
  (`queries/agent-mail.ts`); not found and forbidden read as `unavailable`,
  not as errors.
- Link unfurls in messages stay hover-only; do not add inline unfurls here.

## Checks

From `apps/web`:

- `bun run test src/features/agent-cards`
- `bunx playwright test --config src/features/agent-cards/browser-test/playwright.config.ts`
  (`AGENT_CARDS_SCREENSHOT_DIR` keeps a PNG per card and state)

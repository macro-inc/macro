# agent-requests

## What it is

Agent teammates asking people in a channel or DM for something, as a typed
timeline event (`agent_requested`), shown as a fixed-height card in the
timeline. Credential requests answered from the team vault are the only kind;
`AgentRequestEvent` is a union so yes/no approvals and choices can join it.

## How it works

The channel decodes the frozen payload (`queries/decode.ts`, snake_case like
every activity payload) and mounts `agent-request.tsx`, which builds the
production `AgentRequestsContext` and switches desktop/touch views. The live
state is a separate read (`queries/credential-requests.ts`); answering posts an
item id, never a value, and the response replaces the cached state. The vault
picker and the answered item's name read vault metadata over GraphQL through
the normalized cache (`queries/vault-items.ts`, documents in
`features/passwords/graphql/`): one page of the need's kind with each item's
`canGrantToAgent`, ranked by the host or the typed search; the site filter is
applied to that page here.

## Start here

- `context/agent-requests-context.tsx`: the contract the app (and the backend
  routes behind it) must satisfy.
- `core/request.ts`: state derivation (expiry by time), the picker's query and
  filtering, the new item's draft.
- `agent-request.tsx`: production wiring and the device switch.

## Scope

- Owns: the request card, the vault picker and new-item sheets, the credential
  request HTTP adapter, the picker's vault read.
- Not here: the vault itself, its item form/list and its GraphQL documents →
  `features/passwords`; the timeline and its other rows → `features/channel`;
  the shared card frame → `features/agent-cards/components/kit`.

## Recipes

- Add a request kind: extend `AgentRequestEvent` and its decoder, then the
  card's state and actions; unknown kinds decode to undefined and fall back to
  the generic activity row.

## Checks

- `bun run test src/features/agent-requests`
- `tests/view-parity/isolated-network.sh "" bunx playwright test --config src/features/agent-requests/browser-test/playwright.config.ts`
  (set `AGENT_REQUESTS_SCREENSHOT_DIR` for screenshots of every state)

## Gotchas

- The channel list measures a row once: every part of the card has a fixed
  height in every state, including while the team or state loads.
- Who may answer is the server's `canAnswer` (default: the agent's owner or the
  item's managers); the card only gates on it and on expiry.
- Never put a value, name typed into the form, or purpose text in spans: ids,
  kinds and outcomes only.
- No copy controls for card fields anywhere here; card values reach payment
  forms only through a later vault fill bridge.

## Related

- Rules: `.agents/rules/web/architecture.md` (FE-33), `.agents/rules/web/mobile.md` (FE-70)
- Docs: `docs/agent-guide/channels.md` (Agent request cards)

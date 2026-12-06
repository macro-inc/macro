# agent-requests

Agent teammates asking people in a channel or DM for something, as a typed
timeline event (`agent_requested`) shown as a fixed-height card: credential
requests answered from the team vault, and approvals (yes/no before a risky
action, with the agent's screenshot). `AgentRequestEvent` is a union.

## How it works

The channel decodes the frozen payload (`queries/decode.ts`, snake_case) and
mounts `agent-request.tsx`, which builds `AgentRequestsContext` and switches
desktop and touch views. Live state is a separate read
(`queries/credential-requests.ts`); answering posts an item id, never a value,
and the response replaces the cached state. The vault picker reads vault
metadata over GraphQL through the normalized cache (`queries/vault-items.ts`):
one page of the need's kind with each item's `canGrantToAgent`; the site
filter is applied to that page here. An approval's state, approve and decline
go through `queries/approval-requests.ts` the same way (`state-routes.ts` is
the shared caller).

## Scope

- Not here: the vault, its item form and list, and its GraphQL documents →
  `features/passwords`; the timeline → `features/channel`; the card frame →
  `features/agent-cards/components/kit`.
- Add a request kind: extend `AgentRequestEvent` and its decoder, then the
  card's state and actions; unknown kinds fall back to the generic activity row.

## Gotchas

- The channel list measures a row once: every part of the card has a fixed
  height in every state, including while the team or state loads.
- Who may answer is the server's `canAnswer` (approvals: the people the agent
  asked); the card gates only on it and on expiry. An approval's screenshot
  frame has a fixed height whenever the request has one.
- Never put a value, a name typed into the form, or purpose text in spans:
  ids, kinds and outcomes only.
- No copy controls for card fields; card values reach payment forms only
  through a later vault fill bridge.

## Checks

From `apps/web`:

- `bun run test src/features/agent-requests`
- `tests/view-parity/isolated-network.sh "" bunx playwright test --config src/features/agent-requests/browser-test/playwright.config.ts`
  (`AGENT_REQUESTS_SCREENSHOT_DIR` keeps screenshots of every state)

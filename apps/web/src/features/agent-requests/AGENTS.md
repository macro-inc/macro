# agent-requests

Agent teammates asking people in a channel or DM for something, as a typed
timeline event (`agent_requested`) shown as a fixed-height card: credential
requests answered from the team vault, and approvals (yes/no before a risky
action, with the agent's screenshot). `AgentRequestEvent` is a union.

## How it works

- The channel decodes the frozen snake_case payload (`queries/decode.ts`) and
  mounts `agent-request.tsx`, which builds `AgentRequestsContext`.
- Live state is a separate read (`queries/credential-requests.ts`,
  `queries/approval-requests.ts`, sharing `state-routes.ts`). Answering posts
  an item id, never a value; the response replaces the cached state.
- The vault picker reads one page of the need's kind over GraphQL through the
  normalized cache (`queries/vault-items.ts`), each item with
  `canGrantToAgent`; the site filter is applied to that page here.

## Scope

- Not here: the vault, its item form and list, and its GraphQL documents →
  `features/passwords`; the timeline → `features/channel`; the card frame →
  `features/agent-cards/components/kit`.
- Add a request kind: extend `AgentRequestEvent` and its decoder, then the
  card's state and actions; unknown kinds fall back to the generic activity row.

## Gotchas

- The channel list measures a row once: every part of the card, including an
  approval's screenshot frame, has a fixed height in every state, also while
  the team or state loads.
- Who may answer is the server's `canAnswer` (approvals: the people the agent
  asked); the card gates only on it and on expiry.
- Never put a value, a name typed into the form, or purpose text in spans:
  ids, kinds and outcomes only.
- No copy controls for card fields; card values reach payment forms only
  through a later vault fill bridge.

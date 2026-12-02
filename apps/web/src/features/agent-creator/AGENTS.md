# Agent creator

## What it is

Agent teammates: the page Invite Agent opens (Settings → Members, the settings
sidebar) to add one. It names the agent, confirms its computer, prices and
card, and hands over to the new agent's DM, where its setup shows
(`features/settings/views/team-agent-dm-status.tsx`).

## Start here

- `core/steps.ts`: the steps, in order. New steps (face, role, personality)
  go into `CREATOR_STEPS` and a `Match` in `views/shared/creator-form.tsx`.
- `primitives/create-agent-creator.ts`: state and Add, over injected
  capabilities.
- `agent-creator-view.tsx`: the entry; wires the queries and the device
  switch. Opened as split content `AGENT_CREATOR_CONTENT`.

## Scope

- Owns: the creator's steps, its draft for Update card, Add's refusals.
- Not here: the DM's setup panel and banner, the Members rows, buying a
  declined agent a computer again → `features/settings`.

## Gotchas

- Add never waits for the agent: the card is charged after the server
  answers, so a later decline shows in the DM, not here.
- Agents get one computer and no size picker; `agentComputerOffer` takes the
  first size on sale until the server offers only one.
- Confirm names no price for computer time: the rate is the backend's
  (per-minute billing's `usage_price`); read it from there once it is served,
  never a constant here.

## Checks

From `apps/web`:

- `bun run test src/features/agent-creator src/features/settings`
- `bunx playwright test --config src/features/settings/browser-test/team-agents/playwright.config.ts`

## Related

- Docs: `docs/agent-guide/settings.md` (Agent teammates)

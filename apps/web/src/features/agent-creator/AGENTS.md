# Agent creator

## What it is

Agent teammates: the page Invite Agent opens (Settings → Members, the settings
sidebar) to add one. It names the agent, confirms its computer and what it
costs, and hands over to the new agent's DM, where its setup shows
(`features/settings/views/team-agent-dm-status.tsx`).

## Start here

- `core/steps.ts`: the steps, in order. A new step goes into
  `CREATOR_STEPS` and a `Match` in `views/shared/creator-form.tsx`.
- `components/character-steps.tsx`: Face, Role and Personality, marked work
  in progress until the native creator replaces them. Presets are in
  `core/character.ts`; the faces are `public/agent-faces/*.svg`.
- `primitives/create-agent-creator.ts`: state and Add, over injected
  capabilities.
- `agent-creator-view.tsx`: the entry; wires the queries and the device
  switch. Opened as split content `AGENT_CREATOR_CONTENT`.

## Scope

- Owns: the creator's steps and Add's refusals.
- Not here: the DM's setup panel and banner, the Members rows →
  `features/settings`.

## Gotchas

- Add never waits for the agent: it hands over to the DM once the server
  answers.
- Face, role and personality go on the agent (`avatarUrl`,
  `jobDescription`, `personality`); nothing is kept client-side. A preset
  face is sent on the app's origin, and the server refuses a picture that
  isn't `https://`, so a plain-http local origin can't send one.
- Agents get the one computer on sale (`GET /team/computers/offer`); Add sends no size.
- Computers are free for now: Confirm prices model usage only and names no
  computer price. Never put a rate constant here.

## Checks

From `apps/web`:

- `bun run test src/features/agent-creator src/features/settings`
- `bunx playwright test --config src/features/settings/browser-test/team-agents/playwright.config.ts`

## Related

- Docs: `docs/agent-guide/settings.md` (Agent teammates)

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
  in progress until the native creator replaces them. The Face step's
  portrait picker (`components/portrait/`) comes from the agents view's New
  agent dialog (#12978); the face itself is drawn by
  `@macro-inc/agent-portrait` (`packages/agent-portrait`), the same markup an
  agent draws when it changes its own face, so `GeneratedPortrait`, the
  banner and the stored PNG (`portrait-image.tsx`) render its strings.
- `primitives/create-agent-creator.ts`: state and Add, over injected
  capabilities.
- `agent-creator-view.tsx`: the entry; wires the queries and the device
  host. Opened as a channel under a temporary `agent-draft-` id
  (`agentCreatorContent`, `primitives/agent-drafts.ts`), in the Agents view
  at `/app/agents/dm/agent-draft-…` with the draft's row at the top of its
  Agents section: the channel block renders it as a DM, with the teammate
  sidebar beside it. A narrow pane or a phone opens the channel itself.

## Scope

- Owns: the creator's steps and Add's refusals.
- Not here: the DM's setup panel and banner, the Members rows →
  `features/settings`.

## Gotchas

- Every step stays mounted, stacked in one grid cell, with the others
  `invisible` and `inert` (`views/shared/creator-form.tsx`): the card keeps
  its tallest step's height so the footer never moves. Status that comes and
  goes reserves its space (Face's failed save) or goes on the footer's action
  (Saving…, Adding…). Kobalte's `autoResize` measures before a hidden step
  has its width, so the step textareas keep a fixed `rows`.

- Add never waits for the agent: it hands over to the DM once the server
  answers.
- On phones the creator is a page of its own: an empty `accessory`
  `FloatRegion` stands the floating New button down while it shows.
- Face, role and personality go on the agent (`avatarUrl`,
  `jobDescription`, `personality`). Until Add the draft is UI state in this
  tab's memory (`agent-drafts`), never stored: closing the creator without
  Add (`dismissAgentDraft` on cleanup), its row's X, or a reload ends it. Leaving Face stores the portrait
  as a static file; a failure stays on Face with Retry or going on without a
  picture, never a silent drop. The server refuses a picture that isn't
  `https://`.
- Agents get the one computer on sale (`GET /team/computers/offer`); Add sends no size.
- Computers are free for now: Confirm prices model usage only and names no
  computer price. Never put a rate constant here.

## Checks

From `apps/web`:

- `bun run test src/features/agent-creator src/features/settings`
- `bunx playwright test --config src/features/settings/browser-test/team-agents/playwright.config.ts`

## Related

- Docs: `docs/agent-guide/settings.md` (Agent teammates)

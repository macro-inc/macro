# Agent creator

The page Invite Agent opens (Settings → Members) to add an agent teammate: it
names the agent, confirms its computer and cost, and hands over to the new
agent's DM, where setup shows (`features/settings/views/team-agent-dm-status.tsx`).

## Start here

- `core/steps.ts`: the steps, in order. A new step goes into `CREATOR_STEPS`
  and a `Match` in `views/shared/creator-form.tsx`.
- `primitives/create-agent-creator.ts`: state and Add, over injected
  capabilities.
- `agent-creator-view.tsx`: the entry. It opens as a channel under a temporary
  `agent-draft-` id (`primitives/agent-drafts.ts`) at
  `/app/agents/dm/agent-draft-…`, rendered as a DM beside the teammate sidebar.
- `components/character-steps.tsx`: Face, Role and Personality. Faces are drawn
  by `@macro-inc/agent-portrait`, the same markup an agent draws for itself.

## Gotchas

- Every step stays mounted in one grid cell, the others `invisible` and `inert`,
  so the card keeps its tallest step's height and the footer never moves.
  Status that comes and goes reserves its space or goes on the footer action.
  Step textareas keep a fixed `rows`: Kobalte's `autoResize` measures before a
  hidden step has its width.
- Add never waits for the agent: it hands over to the DM once the server
  answers.
- Until Add, the draft is UI state in this tab's memory, never stored: closing
  the creator via its X, Cancel, Escape, backdrop click, or its sidebar row's X
  (`leaveAgentCreator` / `dismissAgentDraft`), or a reload ends it; a draft URL
  this tab doesn't know opens a fresh creator in its place, and view restoration
  never captures ephemeral draft URLs (`shouldCaptureAgentsRoute`).
- Leaving Face stores the portrait as a static file; a failure stays on Face
  with Retry or going on without a picture, never a silent drop. The server
  refuses a picture that isn't `https://`.
- On phones the creator is its own page: an empty `accessory` `FloatRegion`
  stands the floating New button down.
- Add sends no computer size (`GET /team/computers/offer`). Computers are free
  for now: Confirm prices model usage only; never put a rate constant here.

## Checks

From `apps/web`:

- `bun run test src/features/agent-creator src/features/settings`

Docs: `docs/agent-guide/settings.md` (Agent teammates).

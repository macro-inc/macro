# Teammate sidebar

Right sidebar in a 1:1 DM with an agent teammate (`enable-agent-teammates`):
identity header, status, and lazy panes (Tasks, Computer, Costs, Mail, People, Access).

## Start here

- `views/teammate-sidebar.tsx`: `useDmTeammate`, open and pane state, toggle.
- `teammate-sidebar-panel.tsx`: desktop panel vs mobile sheet.
- `views/shared/teammate-sidebar-body.tsx` + `views/panes/`: one lazy file per
  pane.
- `primitives/teammate-edits.ts`: name, role, portrait, and remove mutations.

## Boundaries

- Not here: the tasks list (`features/tasks-view`), screen session
  (`features/agent-screen`), password requests (`features/passwords`), and
  mailbox and costs queries (`lib/queries/team-agents`).

## Gotchas

- Hosts wrap the whole conversation, header included, in
  `TeammateSidebarProvider` so toggling never remounts the chat. Keep frame,
  panel, and head synchronous; lazy-load only panes behind `PaneLoading`.
- Agent mail is untrusted. Render it only through `components/mail-body.tsx`
  with `@macro-inc/email-renderer` `remote: 'block'`: no Show images override,
  `cid:` images stripped.
- Mail reads the normalized cache (`lib/queries/team-agents/mail.ts`); wrap Mail
  and Costs in `AdminsOnly` (`views/panes/pane-states.tsx`) and gate Computer's
  network row on `useIsTeamAdmin(teamId)` so members never start admin reads. Mail
  polls only during address setup; updates come from `teamAgentMailUpdates`, opened
  before the first read, which re-reads loaded pages on reconnect (no replay).
- Read DM titles via `useConversationName`, not the channel directory name.
- The Tasks pane passes `hideTaskAssignees` and `hideTaskProject` and refreshes
  on `team_agent_tasks_changed` pushes, never by polling.
- Creator draft DMs pass `draft` (no panes until created). In a teammate DM the
  header account-manager controls turn off; the Access pane owns that row.
- Saving a drawn face sends `portrait` + `avatarUrl`; an image upload sends
  `portrait: null`.
- People (owner only, `useAgentOwner`; `enable-teammate-people`) reads the harness via
  `queries/harness-people-source.ts` (generated harness URLs and schemas): unknown acts, channels and reasons fall back,
  never error; only `unavailable` offers Try again (`docs/agent-guide/channels.md`).

## Checks

From `apps/web`:

- `bun run test src/features/teammate-sidebar`
- `bunx playwright test --config src/features/teammate-sidebar/browser-test/playwright.config.ts`
  (`?pane=people&people=empty|asleep|outdated|notyet|notfound|unavailable|failed`, `?viewer=member`)

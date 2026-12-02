# Teammate sidebar

## What it is

The right sidebar in a 1:1 DM with an agent teammate (`enable-agent-teammates`):
face header, status, and one pane at a time (Tasks, Computer, Mail, Access,
Costs). Walkthrough: `docs/agent-guide/channels.md` (agent teammates).

## Start here

- `views/teammate-sidebar.tsx`: `useDmTeammate`, the provider (open state and
  pane, persisted on desktop), the header toggle, and the frame around the
  conversation that measures whether the sidebar docks.
- `teammate-sidebar-panel.tsx`: the device switch: the desktop column
  (`views/teammate-sidebar-panel.tsx`, beside the conversation or over it in a
  narrow pane) or the bottom sheet (`views/mobile/teammate-sidebar.tsx`).
- `views/shared/teammate-sidebar-body.tsx`: header, pane switcher, panes.
- `views/panes/`: one file per pane.

## Scope

- Owns: the sidebar's frame, state and panes.
- Not here: the task list (`features/tasks-view`, embedded through
  `TasksViewProvider`), the screen session (`features/agent-screen`,
  `AgentScreenScope` + `ScreenControls`), password review requests
  (`features/passwords/queries/agent-requests.ts`, `forAgent`), the teammate
  mailbox and costs reads (`lib/queries/team-agents`), and the work log
  (`lib/queries/team-agents/work-log.ts`, the harness's
  `GET /teammates/{agent}/work-log`; Revert posts its `…/revert`).

## Gotchas

- Hosts (`ChannelDetail`, the channel block) mount the provider and frame
  around the whole conversation so opening the sidebar never remounts it.
- In a teammate DM the floating Work panel (`DmWorkProvider disabled`) is off;
  the sidebar replaces it.
- Mail and Costs are owner/admin reads through `/team_agents/{agent}/…`;
  agents still only reach their own mailbox (`crates/agent_mailbox/AGENTS.md`).

- Activity's kinds are a closed list (`core/activity.ts`); a kind this build
  doesn't know is left out and recorded on the `teammate.activity` span as
  `teammate.activity.skipped_kind`, never dropped silently; a known row whose
  detail doesn't parse shows its summary alone and is recorded as
  `teammate.activity.unread_detail`. A failed read, a 404
  included, shows the error with Retry, never an empty journal.

## Checks

- `bun run test src/features/teammate-sidebar` (from `apps/web`)
- Browser: `bunx playwright test --config src/features/teammate-sidebar/browser-test/playwright.config.ts`

# Teammate sidebar

## What it is

The right sidebar in a 1:1 DM with an agent teammate (`enable-agent-teammates`):
face header, status, and one pane at a time (Tasks, Computer, Mail, Access,
Costs). Walkthrough: `docs/agent-guide/channels.md` (agent teammates).

## Start here

- `views/teammate-sidebar.tsx`: `useDmTeammate`, the provider (open state and
  pane, persisted on desktop), the header toggle, and the frame that docks the
  sidebar beside the conversation, overlays it in a narrow pane, or (touch)
  opens `views/mobile/teammate-sidebar.tsx`, a bottom sheet.
- `views/shared/teammate-sidebar-body.tsx`: header, pane switcher, panes.
- `views/panes/`: one file per pane.

## Scope

- Owns: the sidebar's frame, state and panes.
- Not here: the task list (`features/tasks-view`, embedded through
  `TasksViewProvider`), the screen session (`features/agent-screen`,
  `AgentScreenScope` + `ScreenControls`), password review requests
  (`features/passwords/queries/agent-requests.ts`, `forAgent`), the teammate
  mailbox and costs reads (`lib/queries/team-agents`).

## Gotchas

- Hosts (`ChannelDetail`, the channel block) mount the provider and frame
  around the whole conversation so opening the sidebar never remounts it.
- In a teammate DM the floating Work panel (`DmWorkProvider disabled`) is off;
  the sidebar replaces it.
- Mail and Costs are owner/admin reads through `/team_agents/{agent}/…`;
  agents still only reach their own mailbox (`crates/agent_mailbox/AGENTS.md`).

## Checks

- `bun run test src/features/teammate-sidebar` (from `apps/web`)
- Browser: `bunx playwright test --config src/features/teammate-sidebar/browser-test/playwright.config.ts`

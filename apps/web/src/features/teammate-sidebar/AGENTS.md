# Teammate sidebar

## What it is

Right sidebar in a 1:1 DM with an agent teammate (`enable-agent-teammates`):
identity header, status, and lazy panes (Tasks, Computer, Mail, Access, Costs).

## Start here

- `views/teammate-sidebar.tsx`: `useDmTeammate`, open/pane state, header toggle,
  and responsive dock frame.
- `teammate-sidebar-panel.tsx`: desktop (`views/teammate-sidebar-panel.tsx`,
  built on `Resize.Panel` + `ViewSidebar.*`) vs mobile sheet
  (`views/mobile/teammate-sidebar.tsx`).
- `views/shared/teammate-sidebar-body.tsx` + `views/panes/`: header, switcher,
  and one lazy-loaded file per pane.
- `primitives/teammate-edits.ts`: owner/admin name, role, portrait, and remove
  mutations (`PATCH /team_agents/{agent}`, `../settings/views/remove-team-agent.tsx`).

## Scope & boundaries

- Owns: sidebar frame, open/pane state, and pane hosts.
- Not here: tasks list (`features/tasks-view`), screen session
  (`features/agent-screen`), password requests (`features/passwords`), account
  manager access row (`features/account-manager`), mailbox/costs queries
  (`lib/queries/team-agents`).

## Gotchas

- **Mount around the whole conversation:** Hosts (`ChannelDetail`, channel
  block, agent creator) wrap the entire conversation including header in
  `TeammateSidebarProvider` and frame so toggling never remounts the chat. Keep
  frame/panel/head synchronous (no lazy boundary above them); lazy-load only
  individual panes behind `PaneLoading`.
- **Untrusted agent mail & live cache:** Costs is an owner/admin read via
  `/team_agents/{agent}/costs`; Mail reads GraphQL through the normalized cache
  (`lib/queries/team-agents/mail.ts`: `teamAgentMailbox` rows without bodies,
  `teamAgentMailMessage` by GraphQL `id`, returning `null` to non-owner/admins).
  Mail has no poll except address setup (5 s / 30 s); updates arrive via
  `teamAgentMailUpdates` opened before first read (re-reads loaded pages on
  reconnect since the server replays nothing; `NOT_FOUND` stops it). Render
  opened mail (`TeamAgentMail` from `lib/queries/team-agents/mail-model.ts`)
  exclusively through `components/mail-body.tsx` → `@macro-inc/email-renderer`
  with `remote: 'block'` (`core/mail-body.ts`, no Show images override; strip
  `cid:` images).
- **Live naming & task pushes:** Read teammate DM titles/placeholders via
  `useConversationName` (team agents cache), not the channel directory name.
  Tasks pane passes `hideTaskAssignees` and `hideTaskProject`, and refreshes
  on gateway `team_agent_tasks_changed` pushes (`useTeamAgentTasksChanged`)
  with no polling.
- **Draft DM & account manager:** Creator draft DMs pass `draft` (no panes until
  created). In a teammate DM, header/in-chat account-manager controls turn off
  (`useTeammateSidebar()?.teammate()`) so the Access pane owns that row.
- **Portraits:** Saving a drawn face sends `portrait` + `avatarUrl`; an image
  upload sends `portrait: null`.

## Checks

From `apps/web`:

- `bun run test src/features/teammate-sidebar`
- `bunx playwright test --config src/features/teammate-sidebar/browser-test/playwright.config.ts`

## Related

- `docs/agent-guide/channels.md` · `crates/agent_mailbox/AGENTS.md`

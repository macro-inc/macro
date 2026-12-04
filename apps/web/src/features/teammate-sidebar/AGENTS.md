# Teammate sidebar

## What it is

The right sidebar in a 1:1 DM with an agent teammate (`enable-agent-teammates`):
face header, status, and one pane at a time (Tasks, Computer, Costs, Mail,
People, Access). Walkthrough: `docs/agent-guide/channels.md` (agent teammates).

## Start here

- `views/teammate-sidebar.tsx`: `useDmTeammate`, the provider (open state and
  pane, persisted on desktop), the header toggle, and the frame around the
  conversation that measures whether the sidebar docks.
- `teammate-sidebar-panel.tsx`: the device switch: the desktop column
  (`views/teammate-sidebar-panel.tsx`) or the bottom sheet
  (`views/mobile/teammate-sidebar.tsx`).
- The desktop column is built from the left sidebar's parts: a
  `Resize.Panel` in the frame's `Resize.Zone` (1px dragging divider,
  `collapsed` when hidden, width saved in `macro:pref:teammate-sidebar:width`,
  bounds in `core/layout.ts`), `ViewSidebar.Root`/`Header`/`Control`, and in
  a narrow pane an overlay with `CollapseTransition` and no scrim. A narrow
  pane starts with it hidden (the frame reports it through `setNarrow`).
  Don't give it a one-off container or handle.
- `views/shared/teammate-sidebar-body.tsx`: header, pane switcher, panes.
- `primitives/teammate-edits.ts`: what owners and admins change from the
  head (`components/teammate-identity.tsx`) and the DM header's avatar
  (`views/teammate-header-face.tsx`, in Chat's `ChannelDetailTitle` and the channel split's `ChannelTopLeft`): the face through the creator's
  `PortraitPicker` (`views/shared/teammate-face-dialog.tsx`, stored with
  `storeFace` as its picture), the name and the role, all through
  `PATCH /team_agents/{agent}` (`useUpdateTeamAgentMutation`). Everyone else
  sees them read only. The head's ⋯ (`TeammateIdentity`'s `menu`) holds
  Remove agent for the same viewers, with Members' confirmation
  (`features/settings/views/remove-team-agent.tsx`); once removed the
  teammate is no longer the team's, so the sidebar goes and the DM stays.
- `views/panes/`: one file per pane.
- People (`views/panes/people-pane.tsx`, `person-view.tsx`) is read only,
  behind the remote `enable-teammate-people` flag (on in dev builds; the
  harness checks the same key): who the teammate knows, each with a status
  (Close … On thin ice), and per person its opinion (its own words, the
  feeling words, like/trust/respect over 90 days with a dot per moment that
  moved them) and its notable moments (the acts it recorded, with what each
  moved: there is no log of everyday messages, and a private act never shows
  its note). It follows the teammate `people` capability
  (`packages/teammate/behavior/capabilities/people`) and reads a
  `PeopleSource` (`context/people-source.tsx`): in the app
  `harnessPeopleSourceFor` (`queries/harness-people-source.ts`), which maps
  the harness's answer (`GET /teammates/{agent}/people[/{key}]`, hand-written
  client `lib/service-clients/service-agent-harness/teammate-people.ts`) onto
  the model in `core/people.ts`. A read is `ready`, `asleep` (never woken for
  it), `outdated` (old image or runtime) or `unavailable` (Try again, like a
  failed request); an act or channel this build doesn't know reads as
  `other` / none, never an error. Only the teammate's owner sees it
  (`useAgentOwnerId`: the creator while on the team, else the team owner, as
  the harness decides; it answers 404 to anyone else). The load runs under a
  `teammate.people` flow from the pane's click (`beginInteraction`) to the
  harness. Its `teammate.people.list`/`.card` spans carry states, counts and
  the hashed agent id, never a name, note or person id (the HTTP span under
  them has the route, with the agent's id as every `/teammates/` route does).
  Only records stay fresh (a minute); an asleep, outdated or unreachable
  answer is read again when the pane next opens, and an asleep one every
  minute while it shows.

## Scope

- Owns: the sidebar's frame, state and panes.
- Not here: the task list (`features/tasks-view`, embedded through
  `TasksViewProvider`), the screen session (`features/agent-screen`,
  `AgentScreenScope` + `ScreenControls`), password review requests
  (`features/passwords/queries/agent-requests.ts`, `forAgent`), the Access
  pane's account manager row (`features/account-manager/account-manager-access-row.tsx`), the teammate
  mailbox and costs reads (`lib/queries/team-agents`).

## Gotchas

- Hosts (`ChannelDetail`, the channel block, the agent creator's hosts)
  mount the provider and frame around the whole conversation, header
  included where the host draws one, so the sidebar runs the full height
  and opening it never remounts the conversation.
- The frame, panel and head render in the conversation's own pass (no
  lazy import above them); only each pane's code loads lazily, behind
  `PaneLoading`.
- A teammate DM's header, split title and composer placeholder read the
  teammate's name through `useConversationName` (the team's agents cache,
  which a rename updates), not the channel directory's DM name.
- The Tasks pane passes `hideTaskAssignees` and `hideTaskProject`: every
  task in it is the teammate's, and at the pane's width those columns left
  the title a few letters.
- The Tasks pane reads its list again on the gateway's
  `team_agent_tasks_changed` for its teammate (`useTeamAgentTasksChanged`,
  `lib/queries/team-agents/activity.ts`), which agent_harness_service sends
  to the DM's viewers when a task assigned to the teammate changes. It has
  no poll: a push missed while the socket was down shows on the next change
  or the next time the pane opens.
- The portrait editor opens on `TeamAgent.portrait` (the look the picture was
  drawn from); saving a drawn face sends it with `avatarUrl`, an upload sends
  `portrait: null`.
- Empty and error states go through `PaneMessage`/`PaneError`, which fill
  the pane and sit a fixed distance below its top in every pane.
- The agent creator's draft DM mounts `TeammateSidebarProvider` with a
  `draft` (no `teammate`): `teammateSubject` is then the draft, and
  `TeammateSidebarBody` shows its face, role and "Not added yet", with no
  panes until the agent exists.
- In a teammate DM the header's account manager button and the in-chat
  account manager cards are off (`useTeammateSidebar()?.teammate()`); the
  Access pane's row replaces them.
- Costs is an owner/admin read through `/team_agents/{agent}/costs`; Mail
  reads GraphQL through the normalized cache (`lib/queries/team-agents/mail.ts`:
  `teamAgentMailbox(agentId)` with a page of rows, no bodies, and
  `teamAgentMailMessage(id)` with the bodies, opened by the row's GraphQL
  `id`, not the provider's). Both, and the Computer pane's network row, are
  for the agent's team owners and admins only: the body wraps Mail and Costs
  in `AdminsOnly` (`views/panes/pane-states.tsx`), so a member's reads never
  start, and gate the network read on `useIsTeamAdmin(teamId)`. The server
  still answers `null` (mail) or `FORBIDDEN` (costs) to anyone else, which
  the panes show as admins only for a role that changes while open. Agents still
  only reach their own mailbox (`crates/agent_mailbox/AGENTS.md`).
- Mail has no poll. Only a mailbox without an address is read again (every
  5 s while it is being set up, 30 s after a failed attempt). Changes arrive
  through `teamAgentMailUpdates`, opened before the mailbox's first read: a
  shown message updates in the cache, a deletion removes its record (the page
  holding it reads again), and a message the list does not show reads the
  first page again. The server replays nothing, so a reopened subscription
  (backing off 0, 1, 3, 10, 30 s) reads every loaded page again; `NOT_FOUND`
  (the viewer lost access) stops it.
- An opened message's body is `components/mail-body.tsx` (`MailBody`), which
  takes a plain `MailBodyContent` (`html`, `replylessHtml`, `text`) and knows
  nothing of the read; `mail-pane.tsx`'s `mailBody` is the one place a
  `TeamAgentMail` (`lib/queries/team-agents/mail-model.ts`) becomes it. HTML goes only through
  `@macro-inc/email-renderer` with `remote: 'block'` (`core/mail-body.ts`):
  agent mail is untrusted, and no Show images override exists. Inline
  (`cid:`) images are removed, since nothing here resolves them through an
  authenticated path.

## Checks

- `bun run test src/features/teammate-sidebar` (from `apps/web`)
- Browser: `bunx playwright test --config src/features/teammate-sidebar/browser-test/playwright.config.ts`
  (`?pane=people`, `?people=empty|asleep|outdated|unavailable|failed`,
  `?viewer=member` for a viewer who doesn't own the teammate). People reads
  invented people (`browser-test/people-fixture.ts`) through the real
  adapter, in the harness's wire shapes.

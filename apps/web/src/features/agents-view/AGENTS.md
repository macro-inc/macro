# Agents workspace

Conversation navigation, agent roster, new-chat composition, and the unified
model selector. Transcripts and runtime live in `features/block-agent`.

## Start here

- `views/AgentsView.tsx`: query, selection, draft, and navigation ownership.
- `views/agents-sidebar/`: desktop sidebar (agent teammates live in Chat's
  Macro mates section; `/agents/dm/<channelId>` still opens a DM beside it);
  `phone-list.tsx` + `phone-sidebar.tsx` on phones.
- `core/model-selection.ts` + `model-selector.tsx`: the one model selector,
  shared by Home, new chats, sessions, universal input, and routines.

## Gotchas

- Reuse Soup entity actions and session archive mutations; no parallel action
  or cache paths. Legacy `components/AgentsSidebar.tsx`, `AgentSessionRow.tsx`
  and `views/AgentSessionListItem.tsx` stay for Home; keep `connections` routable.
- Scope `agents-view.css` with `:where(.agents-scope)` and put `agents-scope`
  on every container (`.agents-view`, `.agents-view-portal`) to avoid root-walk
  restyles.
- `primitives/routed-conversation.ts` runs eagerly on mount: on Back, the
  workspace mounts while the split still reports the previous entry.
- Fetch PR metadata only for open previews, never per row. Show phone totals
  only after pagination is exhausted.
- Model selector: await async host confirmation before dismissing or recording
  recents. On phones mount the card with `forceMount` on `Popover.Root` and a
  `Show` inside the portal; unmounting presence-managed `Popover.Content`
  breaks Kobalte's close state. Run open-autofocus imperatively in `untrack`.
- Custom-agent model pins stay browser-local per account and agent; never
  mutate the agent's shared default. An away machine's cached catalog
  (`cachedAt`) lists and resolves channels but never retires a kept model.
- An agent picked from the new-conversation `@` menu goes through
  `rosterAgentForMention` + `selectAgent`; no second selection path.
- The phone composer keeps file inputs and overlay owners mounted while
  collapsed. Item drops follow the
  [AI composer guide](../../lib/core/component/AI/AGENTS.md).
- Hide the mobile dock (empty `FloatRegion`) only in full-pane session hosts,
  never beside a wide touch list; mark drawer destinations `referredFrom: 'agents'`.
- Omit `SplitHeaderScope.TopBar.leading` when a mobile Routines header owns
  navigation: a hidden placeholder still renders an empty island.

## Checks

From `apps/web`:

- `just test --project app src/features/agents-view`

Docs: [AI chat walkthrough](../../../../../docs/agent-guide/ai-chat.md).

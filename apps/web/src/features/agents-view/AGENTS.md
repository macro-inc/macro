# Agents workspace

Conversation navigation, agent roster, new-chat composition, and the unified
model selector. Transcripts and runtime live in `features/block-agent`.

## Start here

- `views/AgentsView.tsx`: query, selection, draft, and navigation ownership.
- `views/agents-sidebar/`: desktop sidebar and team agent teammates
  (`/agents/dm/<channelId>`); `phone-list.tsx` + `phone-sidebar.tsx` on phones.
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
  mutate the agent's shared default.
- An agent picked from the new-conversation `@` menu goes through
  `rosterAgentForMention` + `selectAgent`; no second selection path.
- The phone composer keeps file inputs and overlay owners mounted while
  collapsed. Item drops follow the
  [AI composer guide](../../lib/core/component/AI/AGENTS.md).
- Suppress the mobile dock only in active session hosts, via an empty
  `FloatRegion`; mark drawer destinations `referredFrom: 'agents'`.
- Omit `SplitHeaderScope.TopBar.leading` when a mobile Routines header owns
  navigation: a hidden placeholder still renders an empty island.
- Model selector Suggested rows are release channels (`channel:<id>`, from
  `@core/component/AI/constant/model-channels`), one per line in the live
  catalog, named after its newest model with no channel tag; All models pins a
  release. Resolve a channel to a concrete id only where a model leaves the
  browser (create, `setModel`, capability lookups); `startPendingSession` and
  `configureSessionModel` refuse `channel:` values, an unresolvable channel never
  sends, and routine targets save the resolved id. Checkmarks follow
  `selection`; `model` is what the trigger names.

## Checks

From `apps/web`:

- `bun run test --project app src/features/agents-view`
- `bunx playwright test --config src/features/agents-view/browser-test/playwright.config.ts`
- `bunx playwright test --config src/features/agents-view/browser-test/teammate-agents/playwright.config.ts`

Docs: [AI chat walkthrough](../../../../../docs/agent-guide/ai-chat.md).

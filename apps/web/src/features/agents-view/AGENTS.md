# Agents workspace

## What it is

Conversation navigation, agent roster, new-chat composition, and unified model
selection. Transcripts and runtime execution live in `features/block-agent`.

## Start here

- `views/AgentsView.tsx`: query, selection, draft, and navigation ownership.
- `views/agents-sidebar/agents-sidebar.tsx` + `teammate-agents-section.tsx`:
  desktop sidebar and team agent teammates list (route `/agents/dm/<channelId>`).
- `phone-list.tsx` + `phone-sidebar.tsx`: phone list, drawer, and routine links.
- `views/archived-conversations/archived-conversations.tsx` +
  `archive-navigation.ts`: `/agents/archive` route and legacy migration.
- `core/conversation-list.ts` + `primitives/conversation-list-view.ts`:
  waiting/favorite partition, sorting, and user preferences.
- `core/model-selection.ts` + `model-selector.tsx` + `views/agent-model-picker.tsx`:
  unified card-first model selector shared across Home, new chats, sessions,
  universal input, and routines.
- `components/mobile-composer/` + `primitives/composer-expansion.ts`: phone
  composer pill/expansion and `ChatComposer` host.

## Scope & boundaries

- Reuse Soup entity actions and session archive mutations; do not add parallel
  action or cache paths.
- Keep legacy `components/AgentsSidebar.tsx`, `AgentSessionRow.tsx`, and
  `views/AgentSessionListItem.tsx` for Home consumers; keep `connections` routable.
- Follow `docs/architecture/frontend-features.md` and `.agents/rules/web/mobile.md`.

## Gotchas

- Scope `agents-view.css` with `:where(.agents-scope)` and place `agents-scope`
  on every container (`.agents-view`, `.agents-view-portal`) to avoid root-walk
  restyles.
- `primitives/routed-conversation.ts` runs eagerly on mount: on Back, the
  workspace mounts while the split still reports the previous entry.
- Fetch PR metadata only for open previews, never eagerly per row. Show phone
  totals only after pagination is exhausted, never loaded-page counts.
- Model selector: await async host confirmation before dismissing or recording
  recents (discarding late account changes); mount phone card via `forceMount`
  on `Popover.Root` with a `Show` inside the portal (unmounting presence-managed
  `Popover.Content` directly breaks Kobalte close state); run open-autofocus
  imperatively under `untrack`.
- Custom-agent model pins stay browser-local per account/agent; never mutate the
  agent's shared default.
- An agent picked from the new-conversation `@` menu must route through
  `rosterAgentForMention` + `selectAgent` (no second selection path).
- Phone composer keeps file inputs and overlay owners mounted while collapsed;
  `ChatComposer` registers `@core/component/AI/primitives/create-composer-item-drop`
  inside `MarkdownShell.onConnect`.
- Suppress mobile dock only in active session hosts via an empty `FloatRegion`
  contribution; mark drawer destinations `referredFrom: 'agents'`.
- Omit `SplitHeaderScope.TopBar.leading` when a mobile Routines header owns
  navigation (a hidden placeholder still renders an empty island).

## Checks

From `apps/web`:

- `bun run test --project app src/features/agents-view`
- `bun run test --project app src/lib/i18n`
- `bunx playwright test --config src/features/agents-view/browser-test/playwright.config.ts`
- `bunx playwright test --config src/features/agents-view/browser-test/teammate-agents/playwright.config.ts`
- `bun run type-check`

## Related

- [AI chat walkthrough](../../../../../docs/agent-guide/ai-chat.md) ·
  [Web guide](../../../AGENTS.md)

# Agents workspace

Status: redesigned desktop/phone lists, shared model selection, phone composer, and phone session header.

## What it is

The Agents workspace owns conversation navigation, the agent roster, and new-chat composition. Transcript and runtime behavior belong to `features/block-agent`.

## Start here

- `views/AgentsView.tsx`: production query, selection, draft, and navigation ownership.
- `phone-list.tsx`, `components/phone-list-section.tsx`, and `components/phone-list-leading.tsx`: phone list, in-flow headings, shared leading slots, archive, favorites, bubbles, and existing entity actions.
- `phone-sidebar.tsx` and `views/mobile/agents-navigation.tsx`: shell-owned phone drawer and shared routine list data.
- `core/phone-list.ts`: phone waiting/favorite partition (over the shared `partitionPinnedConversations`) and startable agent selection.
- `primitives/mobile-agent-request.ts`: selection handoff to the mounted accessory composer.
- `views/agents-sidebar/agents-sidebar.tsx`: redesigned desktop list composition.
- `views/agents-sidebar/teammate-agents-section.tsx` and `core/teammate-agents.ts`: the team's agent teammates above the desktop lists (layout from #12978); a row opens the DM beside the sidebar (`primitives/open-teammate-dm.ts`, `views/agent-dm-pane.tsx`, route `/agents/dm/<channelId>`). + opens the agent creator there under an `agent-draft-` id, whose row (face, name as typed) heads the section until the added teammate's row has its DM.
- `views/archived-conversations/archived-conversations.tsx`: archived conversations in the main pane.
- `archive-navigation.ts`: durable `/agents/archive` route identity and migration from legacy in-place Archived state.
- `core/conversation-list.ts` and `primitives/conversation-list-view.ts`: sorting, waiting/favorite partition, and user-scoped preferences.
- `views/shared/conversation-row/`: new row composition; shared status/code presentation is under `components/`.
- `core/model-selection.ts`, `primitives/model-selector-navigation.ts`, and `model-selector.tsx`: shared selector logic and platform entry; trigger parts live under `views/shared/`.
- `views/NewChatPage.tsx` and `primitives/workspace-mode.ts`: the new-conversation composer Home, the Agents page and the phone accessory mount, and whether it has a Chat / Code switch.
- `views/agent-model-picker.tsx`: model-only adapter for universal-input AI drafts and routine targets; does not add unsupported effort or speed settings.
- `views/shared/code-details-drawer/`: common phone PR/branch drawer for rows and the session header.
- `queries/session-code-details.ts`: bounded session-ID/owner lookup for cold header code identity.
- `../block-agent/views/mobile/redesigned-session-header/`: normal-weight session title, code details, Info, and retained action owners.
- `components/mobile-composer/`: phone Root, editor, controls, attachment and send parts; `ChatComposer` retains shared editor behavior.
- `primitives/composer-expansion.ts`: focus/blur and open-sheet expansion state.
- Phone attachment chips reuse `Input.Attachments appearance="chips"`; Home and session composers retain the default previews.

## Boundaries

- Scope `agents-view.css` rules with `:where(.agents-scope)`, and give every container that renders them (`.agents-view`, `.agents-view-portal`) the `agents-scope` class: a multi-class `:where()` or a `… *` rule makes every element in the app walk to the root on each restyle (see the web guide's whole-page restyle section).
- Use the unified selector for Home, new chats, inline and standalone sessions, universal-input AI drafts, and routine agent/model targets; keep old picker components unwired for reference and preserve each host's preference and mutation ownership.
- Keep `components/AgentsSidebar.tsx`, `AgentSessionRow.tsx`, and `views/AgentSessionListItem.tsx` for reference and Home consumers.
- Preserve Home row geometry and activity rendering when extracting shared behavior.
- Reuse Soup entity actions and session archive mutations; do not add another action or cache path.
- Fetch PR metadata only for an open preview, never eagerly for every conversation row.
- Show phone conversation and archive totals only after the shared query is exhausted; never present a loaded-page count as a total.
- Keep the `connections` page routable even though the redesigned navigation omits it.
- Preserve `agents-conversation-list-view-v1` filters when changing sort; legacy grouping does not determine the redesigned list.
- Persist phone Archived filters separately from Conversations so an active unread filter cannot hide archived history on entry.
- Navigate Archived through `/agents/archive` under the app base; retain shared workspace state across Back/Forward, migrate legacy in-place entries without pushing duplicates, and render the archive directly inside ViewShell.Main with its heading in the list's content padding, outside the legacy composer/Topbar wrappers.
- Keep workspace tabs in the current pane and shared Agents mount; derive page and creation intent from the committed entry, consume creation intent on close, and retain the list source and independent phone Conversations/Archived scroll offsets.
- Partition desktop rows once: Waiting on you, Favorites, flagged Open PRs, then Conversations; a waiting favorite stays under Waiting on you and a favorite with an open PR stays in Favorites. Share filters, sort, the `type:id` favorite identity (`primitives/favorite-conversations.ts`) and `partitionPinnedConversations` with the phone list, and fill paging from unpinned Conversations. Open pinned sections share at most 75% of the list height (each at most 40%) and scroll inside their caps, so Conversations keeps its header and rows.
- Keep archive code/date cells pointer-transparent except their actual controls; show an empty archive only after pagination is exhausted, with loading feedback while pages can still supply matches.
- Render desktop row ages in the interface locale on a state-matched trailing fill with a 24px left fade; retain hover/focus visibility and title truncation.
- Show conversation-name tooltips only when their rendered label is truncated; measure `scrollWidth > clientWidth` for each open request rather than caching a mount-time width.
- Give rows the shared touch press (`data-press-surface`, `components/app/mobile/rowPress.ts`) and keep phone rows full-width, nonshrinking, and square; a long press that opens the row's action drawer clears the press (`touchHandler`). Keep button press fills off the title-only hit target.
- Compose action menus from shared Dropdown parts; preserve the OA/OD selector's custom cards, rows, bubbles, slider, and geometry instead of replacing them with generic controls. Separate model-menu groups with labels and spacing, never divider lines, and keep phone choices on MobileDrawer parts.
- Open the unified selector on the model list for Auto (directly in the phone sheet), and on the card for other models; decide only on open, not on later model updates. Keep Back-to-card access for custom-agent Auto keep pins. Thinking and Speed stay on real-model cards; preserve search keyboard handoff, user-scoped recents, agent bubbles, and grouped model/agent pages.
- Make the popover itself the card surface with no outer padding or nested card background; use 8px desktop and 12px phone card padding with an 8px gap below its name row, and keep its model-name control fully rounded. Retain 360px desktop/358px phone card widths, give desktop selection pages their own 400px width and content-driven, capped scroll height, and keep the phone sheet independent. Gate agent Thinking and Speed on capabilities, retain fixed Model rows for single-model runtimes, and keep the no-thinking slot only for plain models.
- Match Model-row and Speed triggers to the unchanged name button: 28px height, 6px/10px horizontal padding and text-sm on desktop; 44px, 10px/12px and text-base with 22px leading on phone; retain rounded-full and matching icon sizes.
- Inherit menu-surface's outline and dark inset edge without changing the selector's custom fill, radius, padding, layout, or cast shadow.
- Open the desktop card and selection pages below the trigger, end-aligned with a 6px gap; flip above only when needed, without changing the phone sheet.
- Await asynchronous host confirmation before dismissing selection pages or recording recents, reject false results, and discard late account changes; keep selector action telemetry open through confirmation. Keep draft model overrides scoped to their selecting account and agent. Reset speed only for confirmed in-memory model picks with no newer explicit speed selection.
- Show a Thinking label in the trigger only when the effective choice differs from the model's advertised default; never treat a confirmed session value as that default. Render See all agents with the shared text-only link Button and a trailing right-arrow icon; override its hover underline locally so only the link color changes.
- Keep custom-agent model pins browser-local per account and agent; preserve pinned overrides across sends, clear pins on the agent default or confirmed catalog retirement, and never mutate the agent's shared default.
- Keep Suggested below Recent, using only fixed frontier matches, excluding Auto and Recent, with at most five models and no full-catalog fallback.
- Preserve newer in-memory model recents when storage writes fail; refresh only changed storage payloads, while accepting selections from other mounted selectors.
- Use semantic hover, active, selected, overlay and shadow tokens throughout the selector; match name and Model-row hover/pressed backgrounds to Speed's button-tertiary tokens, retain accelerated glyphs, and keep the custom Thinking slider's geometry and accent fill, with only its unfilled track using neutral bg-active.
- Keep logo-to-name spacing at `gap-1` and name-to-Thinking spacing at `gap-2` on both platforms; match name and Thinking value type sizes, inset Model rows only on the left by 6px desktop or 10px phone, keep Thinking labels inset on both sides, and keep the full-width slider surface's thumb-range inset in its own padding with an invisible 44px phone thumb hit area.
- Keep model-selector cards and sheets in the composer's active interaction lifetime; dismiss them when navigation removes or hides their trigger, and unmount the card while a phone sheet owns focus.
- Scope model discovery by account, preserve kept models while discovery is pending, and retire them only against a successful catalog for that account.
- Reuse AgentAvatar for selector agent identities at the specified sizes; keep the agents-view circular surface-1 fill and muted glyph rather than the person-avatar treatment.
- Give every More models row its provider logo and keep provider headings text-only; key provider groups by their stable identity, translate agent group headings, and prefer host model labels throughout. Render matching Auto in its own heading-free section on the main, More models, and agent-model pages, including search results; a host's `autoFirst` lists it above the agents on the main page, and an option's `description` is a second, wrapping line under its name.
- Group selector headings and rows in ModelSelectionSection, keep card fields together, and use parent gaps and padding rather than child margins: 24px from agent names to Auto, 16px between model sections, and 32px from agent names to search-only model headings.
- Keep focus on the stable popover before replacing a desktop page, run open-autofocus imperatively under untrack so page changes cannot restart the library focus scope, and wait for the phone sheet's final focus callback before reopening the card. Mount the phone card only through its own open state (`forceMount` on `Popover.Root`, the portal inside a `Show`); never unmount a presence-managed `Popover.Content` with a `Show`: removed before Kobalte sees it close, it keeps its presence and comes back closed over the composer when the sheet goes.
- Render search misses as the shared centered query/icon/Clear search state on every selector page; clearing refocuses the field without scrolling the page, the page's gap separates search from sections by 24px desktop/16px phone, and the search row opts out of drawer dragging. Let the input fill the row height with explicit standard text leading (20px desktop, 24px phone), rather than retaining Input's fixed 32px height.
- The new-conversation composer has two shapes, chosen by `enable-composer-auto-mode` (`createWorkspaceMode().unified`); gate both on that one accessor and keep host mode state unchanged. On, it has no mode switch: the selector offers chat and coding agents together and a pick sets the mode (`selectInItsMode`); Auto, Macro on the `auto` model and the default when no remembered model is on offer, asks `POST /agent-mode-choice` for Chat or Code per prompt, only while a coding agent can start and once Macro's models have loaded (a prompt sent before then goes to Macro on the server's default model, as with the switch); the repository toggle beside + switches Chat and Code by hand; and picking one of Macro's models from Code returns to Chat. Off, Chat / Code Tabs limit the agents offered: shared grouped Tabs for the compact phone accessory and Home's track tabs for full new-session views. Auto is never a mode value. Leave the off path as it is until the flag is removed.
- Keep session model controls inside the composer, with only + (and a new conversation's repository toggle, through `ChatComposer`'s `leadingControls`) on the left and model, dictation, then Send/Stop on the right; full new-session views share Home's mode/repository row below the composer on desktop and phone, while the compact phone accessory retains its upper drawer. Without a mode switch that row holds only the repository picker and opens only in Code; `roomy` keeps the composer's two-row layout while it is closed.
- Use `MobileHeader.Title` with its shared padding and `MobileHeader.Back` with the shell's history action and caret; do not hand-build title or back islands.
- Omit `SplitHeaderScope.TopBar.leading` when a mobile Routines header owns navigation; a hidden placeholder still creates an empty title island.
- Present routine triggers without dot separators: keep one trigger per line or a first-trigger summary with a remaining count, retaining full trigger details.
- Push phone subpages into split history and derive their restored state without navigating again; let nested agent editors consume Back before leaving their list.
- Suppress the mobile navigation dock only in active session hosts with an empty `FloatRegion` contribution; retain header/gesture Back and the shared accessory host's safe-area padding, and restore navigation on list and management pages.
- Use Email's collection-layout NavigationSheet and ViewSidebar sections for phone destinations; Conversations and Archived keep the hamburger, never a title-menu sheet or Archived Back button.
- Mark drawer destinations with the existing `referredFrom: 'agents'` origin and read current router-entry metadata for management-page navigation; drawer entries show the hamburger, external entries and details keep Back.
- Keep phone list headings in normal flow inside their row sections, with no sticky positioning or per-heading offsets; use one vertical scroller, apply MobileListLayout's measured island inset once as its top padding, and use parent gaps/padding instead of child layout margins.
- Align every phone list heading and row-leading slot at 24px, including flat Conversations and Archived; share PhoneConversationRow and PhoneListLeading, and apply the outer gutter once on the section stack, never on individual cards.
- Reuse EmptyStatePanel for exhausted empty phone lists with embedded scrolling disabled; omit search/filter actions and focus the existing accessory composer from Start a conversation.
- Follow Root-and-parts composition and the [frontend feature architecture](../../../../../docs/architecture/frontend-features.md).
- An agent picked from the new-conversation composer's @ menu (Agents page, Home and the phone composer, which all mount `NewChatPage`) becomes the selected agent through `rosterAgentForMention` and `selectInItsMode`, the path a pick from the selector takes; never add a second selection path.
- Keep catalog option identities stable across capability updates; isolate optional speed-marker discovery with Suspense so it cannot detach the editor.
- Keep phone file inputs and overlay owners mounted on blur; let open add-menu, model, and repository controls own keyboard dismissal and count as composer focus, track physical focus separately, and release expansion only after each control's final focus restoration when focus remains outside; aggregate overlapping repository, branch, add-menu, and settings scopes.
- Keep the phone list composer's unfocused 46px pill vertically centered with no Send control; hide controls without unmounting their file or overlay owners.
- Keep phone composer layout measurable while collapsed; animate the clipped shape and editor insets together, reveal inert controls during the final part of the 200ms expansion, and disable transitions for reduced motion.

## Composer boundaries

`ChatComposer` serves new conversations, Home and active sessions. Session state
and sending belong to the host; the composer edits a draft and inserts mentions.

Use `@core/component/AI/primitives/create-composer-item-drop` on the desktop and
phone composer surfaces for app-item drops. Do not treat item rows as native files.
Keep disabled, read-only and dictation states ineligible; preserve source selection.
Keep the drop primitive's readiness hook inside the existing `MarkdownShell.onConnect` callback, alongside draft initialization.

## Checks

From `apps/web`:

- `bun run test --project app src/features/agents-view`
- New-conversation composer in a browser, backend-free (real `NewChatPage` and @ menu, mocked catalogs): `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/path/to/chrome bunx playwright test --config src/features/agents-view/browser-test/playwright.config.ts`. Mention chips render empty there; the started-prompt log shows the mention markup. The fixture runs in development mode, so it mounts the composer without the mode switch. `mention-agent.browser.e2e.ts` also sends on Auto with the Chat-or-Code choice mocked (answered, and never answered), picks a coding agent while the choice is pending (the prompt returns to the input, and reaches that agent on the next send once its repositories have loaded), and drives the repository toggle. The suite's phone and tablet projects (`model-selector.touch.browser.e2e.ts`, the phone accessory composer at `?compact`) open and close the touch model selector with taps, again and again: the card closes on a tap outside, the sheet on its backdrop, a pick and Back, and nothing of it stays on screen.
- `bun run test --project service-clients src/lib/service-clients/service-agent-harness` (the harness client, with the composer's Chat-or-Code choice: what it does at its deadline, its fallback to Chat and what its span records)
- `bun run test --project app src/lib/i18n`
- Teammates list in a browser, backend-free: `bunx playwright test --config src/features/agents-view/browser-test/teammate-agents/playwright.config.ts`.
- `bun run type-check`

From the repository root, run `just check`. Exercise the sidebar, archive actions, PR/branch previews, phone flows, and unchanged Home consumers before release.

## Related

- [AI chat walkthrough](../../../../../docs/agent-guide/ai-chat.md)
- [Web guide](../../../AGENTS.md)

Keep session names and agent-bubble labels at the normal list-row weight on desktop and phone, including archive, preview, and header surfaces; unread uses a dot, never heavier text.

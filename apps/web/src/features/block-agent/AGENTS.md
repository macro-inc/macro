# Agent sessions

Standalone and split agent session transcripts, system event rows, activity
indicators, and `component/AgentComposer.tsx`, which drives the shared AI
composer. Workspace lists, model selection and that composer
(`ChatComposer`) live in `features/agents-view`.

## Gotchas

- **Transcript performance:** Key transcript rows by `FoldedMessage.key`
  (`<turn>:<author kind>`); never rebuild it from `turn` and `author`. Apply
  load/rebase as one keyed `reconcile(messages, { key: 'key' })` (no `merge`),
  and update streamed tail messages in place: never `produce` the whole array
  per append (quadratic on open).
- **Composer & drops:** every AI input (Home, Agents, phone accessory, session
  panes and split blocks, session dialogs) renders `ChatComposer` /
  `ChatSessionInput` from `features/agents-view`; pass surface behavior as
  props (`AgentInputProps`), never a second composer. It leaves uploads and
  sends to the host and keeps library context as mention nodes. Item
  drops follow the [AI composer guide](../../lib/core/component/AI/AGENTS.md):
  never read `editor.lexical` while building the drop target.
- **System events, tool lines & errors:** Render system notifications from fold
  metadata (`components/session-event-row.tsx`) and harness background-task
  reports as `TaskNotificationPart`. Live tool groups share `ActivityLine`.
  Never show generic failure ink or counts (`Failed`, `· N failed`) on tool
  rows or groups: keep status in `data-tool-status`/`data-status` and let the
  agent explain failures (product cards and session-event rows keep outcomes).
- **Reply links:** Route Macro `/app` links in agent replies through
  `AgentReplyLinks` so they open in a split instead of `openExternalUrl`.
- **Live viewers:** Show live viewers via `BlockLiveIndicators` with the
  resolved session ID on `AgentSessionProvider`, never legacy placeholder block
  tracking.
- **Session banners & layout:** Pass session-level banners (`AgentPreviewBanner`, `ConnectorsOutageBanner`) through `AgentBlockLayout`'s `banners` slot so they live inside `ChangesSplit`'s flex column above the transcript and composer. Never render sibling elements before `<ChangesSplit>` inside `<SidePanel.Layout>` — `Resize.Panel` is a block container, so siblings push the `h-full` `ChangesSplit` down and clip the bottom of the composer. On touch the slot clears the floating header and zeroes `contentOffsetTop` for the transcript; hosts never pad either for the header.
- **Subagent UI:** Strictly server-capability/transcript driven (no frontend
  flag branching). `AgentSessionProvider` activates `useSessionSubagents` only when
  `detectSubagentActivity` sees a subagent tool call or `subagent.finished`
  event, so Flag-OFF sessions make zero `/subagents` requests and never mount
  `SubagentDock`.

## Checks

From `apps/web`:

- `bun run test src/features/block-agent`
- `bunx playwright test --config tests/ui/agent-composer/playwright.config.ts`

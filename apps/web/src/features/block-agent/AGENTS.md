# Agent sessions

Standalone and split agent session transcripts, system event rows, activity
indicators, and the `ui/AgentInput.tsx` session composer. Workspace lists and
model selection live in `features/agents-view`.

## Gotchas

- **Transcript performance:** Key transcript rows by `FoldedMessage.key`
  (`<turn>:<author kind>`); never rebuild it from `turn` and `author`. Apply
  load/rebase as one keyed `reconcile(messages, { key: 'key' })` (no `merge`),
  and update streamed tail messages in place: never `produce` the whole array
  per append (quadratic on open).
- **Composer & drops:** `ui/AgentInput.tsx` leaves uploads and sends to the
  host and keeps library context as mention nodes. Share
  `AgentComposerAddMenu` across the Agents view and split session blocks. Item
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

## Checks

From `apps/web`:

- `bun run test src/features/block-agent`
- `bunx playwright test --config src/features/block-agent/browser-test/playwright.config.ts`
- `bunx playwright test --config src/features/block-agent/browser-test/attachments.playwright.config.ts`
- `bunx playwright test --config src/features/agents-view/browser-test/playwright.config.ts session-composer.browser.e2e.ts`

See [`browser-test/README.md`](browser-test/README.md).

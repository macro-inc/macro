# Agent sessions

Standalone and split agent session transcripts, system event rows, activity
indicators, and the `ui/AgentInput.tsx` session composer. Workspace lists and
model selection live in `features/agents-view`.

## Gotchas

- **Transcript rows:** Key rows by `FoldedMessage.key` (`<turn>:<author
  kind>`); never rebuild it from `turn` and `author`. Apply load/rebase as one
  keyed `reconcile(messages, { key: 'key' })` (no `merge`) and update the
  streamed tail message in place: never `produce` the whole array per append
  (quadratic on open).
- **Composer:** `ui/AgentInput.tsx` leaves uploads and sends to the host and
  keeps library context as mention nodes. Share `AgentComposerAddMenu` across
  the Agents view and split session blocks. Item drops follow the
  [AI composer guide](../../lib/core/component/AI/AGENTS.md).
- **System events and tool lines:** Render system notifications from fold
  metadata (`components/session-event-row.tsx`) and harness background-task
  reports as `TaskNotificationPart`. Live tool groups share `ActivityLine`.
- **Tool failures:** Never show failure ink or counts (`Failed`,
  `· N failed`) on tool rows or groups: keep status in
  `data-tool-status`/`data-status` and let the agent explain. Product cards
  and session-event rows keep their outcomes.
- **Reply links:** Route Macro `/app` links in agent replies through
  `AgentReplyLinks` so they open in a split, not `openExternalUrl`.
- **Live viewers:** Show them via `BlockLiveIndicators` with the resolved
  session ID on `AgentSessionProvider`, never legacy placeholder block
  tracking.

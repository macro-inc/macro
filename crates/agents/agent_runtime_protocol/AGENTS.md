# agent_runtime_protocol

The outer wire protocol every coding-agent transport (sandboxed containers,
in-process, Cursor/Codex cloud adapters) speaks: uninterpreted ACP payloads
plus runtime control messages. A new transport passes
`src/testing/wire_conformance.rs`; types the frontend needs are exported by
`src/bin/export_types.rs`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- `PresentedCredential` (`core/src/credential.rs`) redacts `Debug` and wipes
  on drop; never log one.
- `core/src/notification.rs` owns typed system events and their ACP
  metadata/XML. Notification-only invocations use `AgentAction::notification`;
  public control must reject caller-supplied notification metadata.
- `NotificationEvent` holds each kind's typed subject (review id or app
  slug); its stored and logged form is `NotificationPayload` plus a
  `subjectId` string, kept byte-identical by `Notification` and the producer
  API, so never change that JSON shape. The fold reuses `NotificationPayload`
  for its generated TypeScript union (still named `NotificationEvent` there):
  keep Specta derives on event payloads. Import
  settlements carry confirmed partial rows, exact failure totals and a
  truncation flag for sampled details; older events may omit these fields and
  the warning list.
- An `import.planned` notification appends `IMPORT_PLANNED_GUIDANCE`: tell the
  user the plan is ready, never approve it in that turn.
- Allow `<noop/>`, and nothing else, only before any tool call in a
  notification turn; prompt instructions must match the fold's conservative
  treatment of tool activity. The fold drops a `<noop/>` that ends prose, but
  asks for the bare tag.
- UUID prompt actions append their action ID in hidden invocation context for
  ExecuteCode stale-turn fencing, marked `INVOCATION_CONTEXT_META` so the fold
  omits it. Compaction stays the single `/compact` block.
- `withhold_content` prompts are harness-authored only
  (`ControlEvent::authorized` refuses them from callers) and carry
  `WITHHOLD_CONTENT_META`; the projector and the in-process runtime check
  `withholds_content` and record none of that turn's content on traces.

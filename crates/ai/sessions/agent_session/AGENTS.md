# agent_session

Agent session lifecycle, control, sharing, log, queue, naming and archiving.
Runtimes: `agent_harness`/`agent_inmem`. Log fold: `crates/ai/folds/agent_fold`.
Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- MCP credentials never enter the log: storage and readers go through
  `agent_fold_core::log::redact_stored_frame`. A new server-to-runtime
  method is stored without params until it joins `STORED_WHOLE_METHODS`; add
  only methods whose params hold no credential.
- Only a directly authenticated person with edit access answers permissions
  and elicitations. A program's or routine's prompt records
  `PrompterKind::Program` (the user's access, never their decision); unknown
  kinds decode as `System`; an edit keeps the less trusted kind.
- Never expose notification metadata through public controls; history reads
  test `has_trusted_notifications`, never the log's JSON.
- A writer without a claim appends through `create_projected_if_current` and
  refolds on refusal. The fenced writer, Cursor projection and that append lock
  the row `FOR UPDATE`; don't add a `NOWAIT` locker beside them.
- Never touch `is_archived`, `list_hidden` or `work_registration`: triggers keep
  them in step for older replicas; `agent_session_hidden_sync` must sort before
  `agent_session_legacy_warm_write`.
- `release_session` stops an idle actor silently to free memory; a stop anyone
  should see goes through `close_session`.
- `modified_at` is list recency: bump for user-visible work, requested metadata
  changes and warm claims, never runtime claims, recovery or system events. Wrap
  list publishers in `SessionListRealtime` and live log publishers in
  `OrderedAsyncRealtime` so ACP turns never block on gateway fan-out.
- The harness publishes `opened` before provisioning, so Home shows it at once.
- The search indexing lease's `granted_at` is the database clock and versions
  every index write; never use a process clock.
- `ReadAgentSession` folds the full history; raw log limits break replay.
- `source`/`visibility` decide behavior; only `agent_trigger` reads `depth`.
- Following grants no access; non-billable sessions never claim warm rows. Only
  `name_is_generated` names retitle; `auto_archived_at` is never cleared.
- Persist `AcpReady` via fenced log before opening/restoring on a shared runtime.
- Activity hides property events without definition access; merged CRM records check
  as their survivor (`visible_crm_history`). `disable-agent-activity-summary` kills summaries.
- Subagent runs are hidden child sessions (`SessionPurpose::Subagent`, `parent_session_id`),
  watched in-process via `SubagentTurnWatch`; no naming or user notifications.
- An agent without HTTP MCP refusing its servers reopens without them.

Docs: [notifications](../../../../docs/design/agent-session-notifications.md),
[alerts runbook](../../../../docs/runbooks/agent-sessions.md).

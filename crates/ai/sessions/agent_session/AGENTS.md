# agent_session

The agent session entity harness consumers talk to: lifecycle, control,
sharing, the log and queue, naming, archiving. Runtimes are in
`agent_harness`/`agent_inmem`, the log fold in `folds/agent_fold`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- MCP credentials never enter the log: storage and readers go through
  `agent_fold_core::log::redact_stored_frame`. A new server-to-runtime
  method is stored without params until it joins `STORED_WHOLE_METHODS`; add
  only methods whose params hold no credential.
- Only a directly authenticated person with edit access answers permissions
  and elicitations. A program or routine prompt records
  `PrompterKind::Program` (the user's access, never their decision); unknown
  kinds decode as `System`; an edit keeps the less trusted kind.
- Keep notification metadata out of public controls; history reads test
  `has_trusted_notifications`, not the log's JSON.
- A writer without a claim appends through `create_projected_if_current` and
  refolds on refusal. The fenced writer, Cursor projection and that append lock
  the row `FOR UPDATE`; add no `NOWAIT` locker beside them.
- Never touch `is_archived`, `list_hidden` or `work_registration`: triggers keep
  them in step for older replicas; `agent_session_hidden_sync` must sort before
  `agent_session_legacy_warm_write`.
- `release_session` silently stops an idle actor to free memory; a stop users
  should see goes through `close_session`.
- `modified_at` is list recency: bump it for user-visible work, requested
  metadata changes and warm claims, never runtime claims, recovery or system
  events. Wrap new list-field publishers in `SessionListRealtime`.
- The harness publishes `opened` before provisioning the sandbox, so the
  session reaches Home at once.
- The search indexing lease's `granted_at` is the database clock and versions
  every index write; not a process clock.
- `ReadAgentSession` folds the full history; raw log limits break replay and
  turn numbering.
- `source` and `visibility` decide behavior; origin is descriptive. Only
  `agent_trigger`'s teammate depth limit reads `depth`.
- Following never grants access; a non-billable session never claims a warm
  row. Only `name_is_generated` names are retitled; `auto_archived_at` is never
  cleared.
- Persist `AcpReady` through the fenced log before opening or restoring on an
  initialized shared runtime.
- Session activity hides whole property events without current definition access.
- A merged CRM record's old-id rows check as its survivor (`visible_crm_history`).
- Activity summaries read only reader-visible labels;
  `disable-agent-activity-summary` is the kill switch.
- An agent without HTTP MCP that refuses its MCP servers reopens without them.

See [notifications](../../../../docs/design/agent-session-notifications.md),
[alerts runbook](../../../../docs/runbooks/agent-sessions.md).

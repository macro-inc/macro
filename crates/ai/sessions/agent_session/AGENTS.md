# agent_session

Session lifecycle, control, sharing, log, queue, naming and archiving.
Runtimes use `agent_harness`/`agent_inmem`. Logs fold in `crates/ai/folds/agent_fold`.
Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Gotchas

- Strip MCP credentials with `agent_fold_core::log::redact_stored_frame` on log
  reads and writes. Store server-to-runtime params only for
  `STORED_WHOLE_METHODS` entries with credential-free params.
- Only a directly authenticated person with edit access answers permissions
  and elicitations. A program's or routine's prompt records
  `PrompterKind::Program` (the user's access, never their decision); unknown
  kinds decode as `System`; an edit keeps the less trusted kind.
- Never expose notification metadata through public controls; history reads
  test `has_trusted_notifications`, never the log's JSON.
- Without a claim, append via `create_projected_if_current` and refold on refusal.
  The fenced writer, Cursor projection and that append lock `FOR UPDATE`.
  Keep `NOWAIT` lockers off the same row.
- Never touch `is_archived`, `list_hidden` or `work_registration`: triggers keep
  them in step for older replicas; `agent_session_hidden_sync` must sort before
  `agent_session_legacy_warm_write`.
- `release_session` stops an idle actor silently to free memory; a stop anyone
  should see goes through `close_session`.
- `modified_at` is list recency: bump it for user-visible work, requested
  metadata changes and warm claims, never runtime claims, recovery or system
  events. Wrap new list-field publishers in `SessionListRealtime`.
- Publish `opened` before sandbox provisioning so the session reaches Home.
- Capture gateway viewers before hard deletion. Send `deleted` after commit.
  Authorize session and parent trackers eight at a time. Soup deletes via lifecycle.
- Use the search lease's database-clock `granted_at` to version every index write.
- `ReadAgentSession` folds the full history. Raw log limits break replay and turn numbering.
- `source` and `visibility` decide behavior; origin is descriptive. Only
  `agent_trigger`'s teammate depth limit reads `depth`.
- Following never grants access; a non-billable session never claims a warm
  row. Only `name_is_generated` names are retitled; `auto_archived_at` is never
  cleared.
- Persist `AcpReady` through the fenced log before opening or restoring on an
  already-initialized shared runtime.
- Session activity hides whole property events without current definition access.
- A merged CRM record's old-id rows check as its survivor (`visible_crm_history`).
- Activity summaries read only reader-visible labels;
  `disable-agent-activity-summary` is the kill switch.
- An agent without HTTP MCP that refuses its MCP servers is opened again without them.

Docs: [notifications](../../../../docs/design/agent-session-notifications.md),
[alerts runbook](../../../../docs/runbooks/agent-sessions.md).

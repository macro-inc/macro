# agent_session

The agent session entity every harness consumer talks to: lifecycle, control,
sharing, the session log and queue, naming, archiving. Runtimes live in
`agent_harness`/`agent_inmem`, the log fold in `crates/folds/agent_fold`.

## Gotchas

- MCP credentials never enter the log: storage and readers go through
  `agent_fold::domain::log::redact_stored_frame`. A new server-to-runtime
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
- `modified_at` is list recency: bump it for user-visible work, requested
  metadata changes and warm claims, never runtime claims, recovery or system
  events. Wrap new list-field publishers in `SessionListRealtime`.
- The harness publishes `opened` before provisioning the sandbox, so the
  session reaches Home at once.
- The search indexing lease's `granted_at` is the database clock and versions
  every index write; never use a process clock.
- `ReadAgentSession` folds the full history; raw log limits break replay and
  turn numbering.
- `source` and `visibility` decide behavior; origin is descriptive. Only
  `agent_trigger`'s teammate depth limit reads `depth`.
- Following never grants access; a non-billable session never claims a warm
  row. Only `name_is_generated` names are retitled; `auto_archived_at` is never
  cleared.
- Persist `AcpReady` through the fenced log before opening or restoring on an
  already-initialized shared runtime.
- Session activity hides whole property events without current definition access.
- Activity summaries read only reader-visible labels;
  `disable-agent-activity-summary` is the kill switch.
- A caller waits 30 s on a command (`COMMAND_WAIT_TIMEOUT`), but through a
  handshake under way until `HANDSHAKE_GRACE` past the actor's own deadline;
  never bound a caller's wait on a handshake below the actor's.

Docs: [notifications](../../docs/design/agent-session-notifications.md),
[alerts runbook](../../docs/runbooks/agent-sessions.md).

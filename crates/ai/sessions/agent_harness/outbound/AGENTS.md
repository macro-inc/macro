# agent_harness_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_harness`](../AGENTS.md).

## Map

- `agent_prompt_composer`: Compose trigger context for every harness.
- `calendar_time_zones`: A user's time zone is their calendar settings' default, else their primary calendar's.
- `channel_announcer`: Speak for an agent session in its originating thread through the shared message service.
- `channel_prompt_context`: Authorize the origins agent prompts answer into, through the common message application port.
- `connected_apps`: Whether a user has an app connected, as the connectors service decides it: the same answer chat tool loading a…
- `containers`: Which sandbox provider a deployment runs on.
- `conversation_turns`: Durable agent conversation turn journal.
- `cursor`: Cursor cloud agents as a session container provider.
- `daytona`: Daytona sandbox provider and REST client.
- `egress`: Handing a sandbox its one secret, and telling opencode where to spend it.
- `external_replies`: PostgreSQL persistence for external-runtime thread replies.
- `fanout_slots`: PostgreSQL running slots for the agent teammates' fan-out cap.
- `forward`: Replica-addressed `macro_rpc` mTLS gRPC `RpcCommandForwarder` (`:8449`, private-IP anti-SSRF validation, channel pooling, rolling-deploy Redis fallback for `address IS NULL`) and legacy `RedisCommandForwarder`.
- `github_branches`: The branches on a repository a user reaches through Macro's GitHub App.
- also: `github_repositories`, `local`, `managed_containers`, `notifications`, `provision`, `routing`, `session_tasks`, `sidecar`, `tool_approvals`, `acp_pipe`, `codex`

## Checks

- `test-utils` supplies the in-memory journal constructor for the
  `cursor_manager` suite in `backend_integration_tests`.

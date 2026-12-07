# agent_session_core

Models, ports and services, with no direct concrete I/O. Family guide: [`agent_session`](../AGENTS.md).

## Map

- `action_history`: Recover action facts independently of the currently displayed replay history.
- `activity`: Session-authorized history with current access for CRM record content.
- `activity_summary`: A running session's tool calls, summarized as one live status line ("Searching your workspace…") by a cheap mo…
- `agent_conversation`: An agent's conversation in a channel, and the sessions it runs on.
- `audience`: Current authorization for agent session streams.
- `auto_archive`: Archiving a session on its own once its work is done: when its pull requests merge, or when the runtime sessio…
- `coding_agents`: Discover authorized coding personas and start their first session turn.
- `coding_preferences`: What a user's new coding sessions are told to do beyond their assignment.
- `connection`: One runtime connection, shared by every session it carries.
- `control`: Authorization of user and runtime session controls.
- `error`: Domain errors and results for agent sessions.
- `events`: Agent session lifecycle facts, published to `MacroAgentSessionLifecycleTopic` and keyed by session id.
- `lifecycle`: Building lifecycle-event identity from the session's own rows.
- `lifecycle_activity`: Lifecycle events as their owner's activity.
- also: `lineage`, `model`, `name_generation`, `ports`, `pull_request`, `pull_request_links`, `read`, `retitle`, `search`, `service`, `session`, `session_task`, `sharing`, `updates`, `credentials`, `repository_branch`, `routines`, `turn_state`, `working_branch`, `recovery`, `warm`, `list_visibility`, `tool_actions`, `notifications`, `session_list_realtime`

## Public contracts

`search::AgentSessionSearchMetadata` is the single declaration used by search
ports and session repositories. Keep its fields and the authorized-allowlist service contract together;
do not define a second transport or Search-owned copy.

The ACP version and managed workspace constants are declared in core. Public in-memory test support remains gated by
the existing `test-utils` feature; consuming layer tests select it only as a
dev dependency.

Entity-access models and authorization ports come directly from
`entity_access_core`. The
existing session domain services retain authorization and audience policy.

Activity and message contracts are consumed from their actual Core crates
with defaults disabled; Messages keeps the explicit `ports` and `schema`
features. Admission uses the same neutral `ai_admission` port and errors,
while usage models come from `ai_usage_core`. Existing admission gates stay
in core.

Fold log, model, lifecycle, model_selection and testing contracts use the
actual agent_fold_core declarations with defaults disabled. The existing
Core test-utils feature forwards to `agent_fold_core/test-utils`.

## Gotchas

- Callers wait out a handshake under way to the actor's deadline, never less.

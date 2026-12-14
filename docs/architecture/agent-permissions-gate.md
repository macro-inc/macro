# Agent permissions gate

Behind the `enable-agent-permissions` PostHog flag, a conversation's code
mode checks every SDK method a program may call against the agent's policy
before anything runs. Off, every surface is byte-for-byte what it was.

## Code-mode kind

`agent_code_mode_core::CodeModeKind` is `TypeScript` (flag off) or
`Permissions` (flag on). `CodeModeService` resolves it once per (session,
turn) from the session owner's flag (`OwnerRollout`, memoized in
`agent_code_mode/core/src/kinds.rs`), either way, so a turn keeps the kind its model was given
when the flag flips mid-turn and the next turn reads the flag again; an
unreadable flag is off. Routine runs and unseen
background sessions keep `TypeScript` whatever the flag
(`permissions_apply`), and so do a suggestions generation's hidden sessions,
whose brief is TypeScript: the harness names them through
`TypeScriptSessions` (`GenerationSessionsKeepTypeScript`), asked only once the
owner's flag reads on. Every surface takes the turn's kind instead of reading
the flag:

- the internal MCP's `tools/list` and `tools/call`
  (`services/agent_harness_service/src/internal_mcp.rs`): `ExecuteCode`'s
  shape, and `ShowPermissions` / `ChangePermissions` on permissions turns only;
- the in-process agent's turn (`agent_inmem` `TurnRequest::code_mode_kind`):
  its code-mode tool descriptions (`turn_code_tools.rs`), eager tools and the
  static prompt (`PERMISSIONS_PROMPT` appended);
- `ExecuteCode` itself, which refuses a call written for the other kind with
  a fix-it message and records nothing, with one exception
  (`execute_code_kind`): a TypeScript turn runs an `sdk` program with no
  `module`, ungated, as the SDK language, so a client that listed the tools
  while the flag was on (macrod, sandboxes, managed public MCP sessions)
  keeps working after it goes off without reconnecting. A `module` stays
  refused (only a gated run's worker hosts one), and a permissions turn
  never runs a TypeScript call.

The flag-off surfaces are pinned by snapshots generated from main before
the kind existed: `crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test/flag_off_typescript.json`
and `services/agent_harness_service/src/internal_mcp/test/flag_off_typescript.json`.
Regenerate them with `UPDATE_FLAG_OFF_SNAPSHOT=1` only for a change meant to
reach flag-off agents.

## Pipeline

A permissions `ExecuteCode` takes `{execution_id?, acting_as, turn_id, sdk,
module?, timeout_ms?}`. `CodeModeService::run` (`domain/gate.rs` for the
steps) records the execution, then:

1. analyzes `sdk` (`SdkAnalyzer`); diagnostics fail the run verbatim, under
   one line (`CANNOT_ANALYZE`) saying the program was refused, not the call;
2. resolves each method for the owner, agent and session (`AgentPolicies`);
   a method the catalog doesn't know is denied;
3. any deny fails the run with `permission.status = "blocked"`;
4. the owner gate (`ExecutionCredentials::approve`) runs as for TypeScript;
5. any ask holds the program for the session owner (`PermissionHolds`, the
   harness's `EgressPermissionHolds` over `agent_egress` tool approvals under
   slug `macro-sdk`, `HOLD_LIMIT`). Only the owner answers, from their own
   session (`NeedsPerson`); anyone with edit access cancels. "Allow in this
   session" calls `AgentPolicies::allow_for_session`; declines record
   `permission.status = "declined"`;
6. only then is a credential minted and the program run (`SdkRunner`). The
   credential carries the signed `permission_gated` claim (services refuse a
   Document-family handle of the wrong type for such runs, and a request on
   a document that names no handle of it), and the run gets
   the analyzer's method set as `approved_methods`: the runtime backstop
   audits every SDK call against it, never blocking, and the gate records
   what it saw (`audit_called`, `audit_unapproved`, `audit_unwatched` on
   `agent_permissions.gate`, plus a warning naming unapproved keys).

Between steps 1 and 2 the program is type-checked; one that doesn't
type-check fails like a TypeScript program would, before anyone is asked.

Records and receipts carry `module` and `permission` only when present, so
flag-off ones serialize as before. Spans: `agent_permissions.gate` (methods,
outcome, approval id) and `agent_permissions.hold`; never code text.

## Public MCP (managed sessions)

macrod and other egress-routed agents reach code mode through the public MCP
with a managed bearer that names their agent session. A run attributed to a
session follows that session's per-turn kind (`UserPermissions` on
`UserCodeModeService`, sharing the session code mode's memo). On a
permissions turn `tools/list` shows the `{sdk, module?, timeout_ms?}`
`ExecuteCode` and the same gate runs, held in that session so its owner
answers on the card in Macro; a request with a progress token gets a progress
notification every 15 s while it waits, and the run deadline starts after the
hold. With no turn to ask in, an asked program is refused, naming its methods
and saying the person can allow them in Macro. Such a session is taught the SDK
language everywhere: the handshake sends `code_mode_permissions_instructions.md`,
`DescribeCodeTools` is the language one (topics language, errors, module, examples)
with `main({macro, module})` texts, and `ExecuteCode`'s description carries the
language's rules. Callers without a session (OAuth,
API keys, ChatGPT) are never gated and see exactly what they did, pinned by
`services/agent_harness_service/src/public_mcp/tool_service/test/code_mode/flag_off_typescript.json`.

## Wiring

`code_mode::permissions::permission_parts` builds the gate in the harness:
the catalog is the SDK kind table (`sdk_catalog`, `KindTableCatalog`), the
policies are the policy store (`agent_permissions`, `StorePolicies`), holds
go through the `macro-sdk` tool approvals, and programs run on code
execution's two-piece runtime (`ExecutorSdkRunner`: `sdk` as the program,
`module` in its worker). The same catalog and policies back
`ShowPermissions` and `ChangePermissions`. The analyzer is `agent_language::analyze` over the same kind table
(`LanguageAnalyzer`, on its own thread with an 8 MiB stack; its diagnostics
reach the agent rendered). If the table doesn't load, every flag-on program
is refused and nothing runs. After the
analyzer, the program is type-checked (`check_program`, with its module)
before anyone is asked or a credential is minted.

## What the gate doesn't cover

The policy governs SDK methods called from `ExecuteCode` programs. Native
tools a turn still offers outside code mode (routines, notifications,
bookings, imports, `ConnectMcpServer`, connected apps) are not checked against
it, so a deny on an SDK method says nothing about them.

## Who decides, and when nobody can be asked

- The flag is read once per turn for the session owner. When PostHog can't be
  read, the owner's last value read in this process stands, so an outage
  doesn't drop a gated owner back to ungated TypeScript; an owner never read
  falls back to off, with a warning.
- Policies are per user, and a session's are its owner's: in a shared session
  (a channel, someone else prompting), the owner's policy decides and only the
  owner answers an ask, whoever prompted the turn.
- A subagent run acts as the agent that delegated it: its `bot_id` is copied
  from the delegating session's row when the run opens
  (`ParentSession::run_identity` in `agent_session_core::subagent_runs`),
  never taken from the model or the caller, so the agent's policy decides
  the run's programs. A run whose agent is gone fails to open; it never
  falls back to Macro's policy.
- A run's program is held in the run (its turn waits on the answer), but the
  run belongs to its delegating session's conversation
  (`AgentSession::conversation_id`): the policy resolves there, "Allow in
  this session" allows for the whole conversation (later runs included), the
  owner's notification opens the delegating session, its run list
  (`GET /agent-sessions/{parent}/subagents`) carries the run's
  `pendingApprovals`, and its list row reads `blocked` while a run holds one.
  The answer goes to the run: `POST /agent-sessions/{runId}/tool-approvals/{approvalId}`.
- An ask needs a turn to hold in. A session with no active turn (an external
  runtime between turns, a managed MCP call outside one) gets "nobody can be
  asked from here": the program is declined and nothing runs.
- A held program gives back its code-mode admission slot while it waits. Once
  approved it waits up to 30 s for a slot; if it still can't get one, nothing
  runs and the agent is told the approval stands for the session (a one-time
  approval is asked for again) and to resend.
- Analysis runs off the async runtime, at most four at once per process.

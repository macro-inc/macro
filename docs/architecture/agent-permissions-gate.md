# Agent permissions gate

Behind the `enable-agent-permissions` PostHog flag, a conversation's code
mode checks every SDK method a program may call against the agent's policy
before anything runs. Off, every surface is byte-for-byte what it was.

## Code-mode kind

`agent_code_mode::domain::CodeModeKind` is `TypeScript` (flag off) or
`Permissions` (flag on). `CodeModeService` resolves it once per (session,
turn) from the session owner's flag (`OwnerRollout`, memoized in
`domain/kinds.rs`); an unreadable flag is off. Routine runs and unseen
background sessions keep `TypeScript` whatever the flag
(`permissions_apply`). Every surface takes the turn's kind instead of reading
the flag:

- the internal MCP's `tools/list` and `tools/call`
  (`services/agent_harness_service/src/internal_mcp.rs`): `ExecuteCode`'s
  shape, and `ShowPermissions` / `ChangePermissions` on permissions turns only;
- the in-process agent's turn (`agent_inmem` `TurnRequest::code_mode_kind`):
  its code-mode tool descriptions (`turn_code_tools.rs`), eager tools and the
  static prompt (`PERMISSIONS_PROMPT` appended);
- `ExecuteCode` itself, which refuses a call written for the other kind with
  a fix-it message and records nothing.

The flag-off surfaces are pinned by two snapshots generated from main before
the kind existed: `crates/agent_inmem/src/outbound/rig_engine/test/flag_off_typescript.json`
and `services/agent_harness_service/src/internal_mcp/test/flag_off_typescript.json`.
Regenerate them with `UPDATE_FLAG_OFF_SNAPSHOT=1` only for a change meant to
reach flag-off agents.

## Pipeline

A permissions `ExecuteCode` takes `{execution_id?, acting_as, turn_id, sdk,
module?, timeout_ms?}`. `CodeModeService::run` (`domain/gate.rs` for the
steps) records the execution, then:

1. analyzes `sdk` (`SdkAnalyzer`); diagnostics fail the run verbatim;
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
6. only then is a credential minted and the program run (`SdkRunner`).

Between steps 1 and 2 the program is type-checked; one that doesn't
type-check fails like a TypeScript program would, before anyone is asked.

Records and receipts carry `module` and `permission` only when present, so
flag-off ones serialize as before. Spans: `agent_permissions.gate` (methods,
outcome, approval id) and `agent_permissions.hold`; never code text.

## Wiring

`code_mode::permissions::permission_parts` builds the gate in the harness:
the catalog is the SDK kind table (`sdk_catalog`, `KindTableCatalog`), the
policies are the policy store (`agent_permissions`, `StorePolicies`), holds
go through the `macro-sdk` tool approvals, and programs run on code
execution's two-piece runtime (`ExecutorSdkRunner`: `sdk` as the program,
`module` in its worker). The same catalog and policies back
`ShowPermissions` and `ChangePermissions`. Until the SDK language analyzer
(`agent_language`) is wired, the analyzer port is `AnalyzerUnavailable`, so a
flag-on program is refused with a diagnostic and nothing runs. After the
analyzer, the program is type-checked (`check_program`, with its module)
before anyone is asked or a credential is minted.

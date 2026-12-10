# agent_code_mode

Session-authorized ExecuteCode, user-scoped executions for the public MCP
(`core/src/user.rs`), SDK documentation routing, saved execution records and
durable reviews (drafts the owner approves). `SKILL.md` is the agent-facing
TypeScript contract. Process isolation is `../code_execution/outbound`; the
harness wires this crate in `services/agent_harness_service/src/code_mode/`.

## Checks

- `cargo test -p agent_code_mode_core -p agent_code_mode_inbound -p agent_code_mode_outbound --lib` (live local DB, `SQLX_OFFLINE` unset).
- Every whole-program example in `SKILL.md`, `inbound/src/toolset/guides/`, the
  SDK `@agent` guides and the compose-routines skill is fenced `typescript` and
  must type-check (`every_documented_example_type_checks`, run with Deno tests).
- After changing a review type (or a type a draft reuses), run
  `just gen-agent-review-types` in `apps/web`; CI fails on stale output.

## Gotchas

- Credentials carry the session bot for attribution but the selected
  `acting_as` account's permissions. ExecuteCode requires the prompt's
  `turn_id`, and saved retries must match both actor and turn.
- Programs (`source` or `revise`; user runs kept 1 day in Redis via
  `UserPrograms`) are type-checked (`check_program`) before credentials.
- New reviews record `ReviewRecord::turn_id` (`ReviewSession::active_turn`,
  never caller-supplied, kept out of API schema) for owner-wake attribution.
- Never replay an uncertain submitted action. A write refused by its fence goes
  back to pending with the typed `refused` outcome, never `unknown`.
- Only the review's acting account edits or submits. Programs
  (`macro_authorization::is_program_run`) can't decide through HTTP;
  `DecideReview` needs a turn the owner prompted (`PrompterKind::User`).
- Submit waits for `ReviewActions::approvable`, creation asks `presentable`,
  dismissal calls `released`. `review.decided`/`review.settled` are written in
  the save's revision-checked transaction.
- Connected-app calls in a turn someone else prompted are held for the owner's
  approval; credentials never reach the sandbox.
- `ContentSearch`, `NameSearch`, `ListEntities` and `ReadChat` mirror the SDK's
  `search`, `workspace` and `chats` entities; keep their filters in step.
- Generated, never hand-edited: `core/src/ui_commands/navigable_routes.json`
  (`UPDATE_AGENT_ROUTE_TABLE=1` on `apps/web`'s `navigable-routes.test.tsx`)
  and the SDK catalog in `../code_mode_assets` (edit the SDK TSDoc or
  `packages/code-mode-sdk`).
- Import reviews hold one draft. Roll out a server that decodes a new draft
  field before a web build that writes it.
- Invocation attribution is created in the credential issuer; managed MCP
  session provenance comes only from verified request context.
- Read the turn's `CodeModeKind`, never the flag; flag off matches the snapshots.

Docs: `docs/architecture/agent-sdk-guidance.md`,
`docs/design/public-mcp-code-mode.md`, `docs/architecture/agent-permissions-gate.md`.

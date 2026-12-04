# agent_fold

## What it is

Core to agent sessions: folds an agent session's raw ACP/ARP protocol log into
the renderable message vocabulary every caller (harness, web, exports, SDK)
reads sessions through. Builds native (`rlib`) and as wasm (`cdylib`) for the
browser.

## How it works

Raw log frames (`src/domain/log.rs`) go in; `src/domain/fold.rs` folds them,
handling lifecycle and speculative state, and always succeeds; renderable
messages (`src/domain/model.rs`) come out, exposed to the browser through
`src/inbound/wasm.rs`.

## Start here

- `src/domain/fold.rs`: the fold; read its module doc ("Why this cannot fail").
- `src/domain/model.rs`: `FoldedMessage`, `ToolStatus` and the rest of the
  renderable vocabulary.
- `src/domain/model/segment/code_execution.rs`: how code-mode calls read.
- `src/domain/fold/tool_call.rs`: tool calls, including `DisplayResults` views.
- `src/domain/ports.rs`: `FoldedMessageRepo`, the port services call directly.
- `src/testing/fixtures.rs` + `fixtures/`: recordings shared with downstream tests.

## Scope

- Owns: the fold, its model and log vocabularies, lifecycle and speculation,
  and the wasm and wire adapters.
- Not here: per-runtime normalization → `crates/folds/claude_fold`,
  `crates/folds/codex_fold`.

## Boundaries

- Depends on: `agent_runtime_protocol` with `default-features = false` (schema
  only, which keeps wasm possible).
- Used by: `agent_harness_service`, `agent_session`, `agent_harness`,
  `agent_changes`, `webhook`, the other fold crates and the web client: check
  callers before changing `src/domain/model.rs` or `src/domain/ports.rs`.

## Recipes

- Add a message or event kind: `src/domain/log.rs` → `src/domain/fold.rs` →
  `src/domain/model.rs` → `src/inbound/wire.rs` if the browser needs it →
  regenerate types (Checks).
- Decide what a new part is searchable as in `src/domain/model/search.rs`, by
  what its component shows before it is expanded.
- Fold a recorded session: `cargo run -p agent_fold --bin fold_jsonl -- <file>`.

## Checks

- `cargo test -p agent_fold`.
- After changing `src/inbound/wire.rs` or exported model types:
  `cargo run -p agent_fold --bin agent_fold_types` and commit the regenerated
  TypeScript, including `packages/sdk/generated/agent-fold/`.

## Gotchas

- `fold` stays total: an unaccounted frame is logged at `WARN` via `FoldError`,
  never returned as an error.
- Serializing a `Message` applies `redact_stored_frame`; deserialize frames for
  runtime use as `ToRuntimeMessage`, never through `Message`.
- Never commit an unsanitized recording: run `scripts/sanitize_recording.py`
  before anything lands in `fixtures/real/`.
- `readable_text` (session reads), `searchable_text` (search index) and
  `last_text` (live lifecycle and recovery) must agree on what a turn said;
  recovery never guesses an answer from another turn.
- Trust comes from protocol metadata, never from text: server-added context
  blocks are hidden by their block metadata, and only `claude_fold`'s origin tag
  makes a user chunk a `TaskNotification`. Identical XML stays a prompt.
- A trailing `<noop/>` never streams; a reply that is only `<noop/>` is a silent
  turn. Live, stored and replayed folds must agree.
- A resent prompt with the same action id reopens its unanswered turn instead of
  showing twice.
- Only a user-issued `set_model` splits a turn.

## Related

- Docs: [fold crates](../README.md),
  `services/agent_harness_service/AGENTS.md`

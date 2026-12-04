# agent_fold

Folds an agent session's raw ACP/ARP protocol log into the renderable message
vocabulary every caller (harness, web, exports, SDK) reads sessions through.
Builds native and as wasm for the browser, so `agent_runtime_protocol` stays
`default-features = false`. Per-runtime normalization lives in
`crates/folds/claude_fold` and `crates/folds/codex_fold`.

## Gotchas

- `fold` stays total (see the "Why this cannot fail" module doc): an
  unaccounted frame is logged at `WARN` via `FoldError`, never returned.
- Serializing a `Message` applies `redact_stored_frame`; deserialize frames
  for runtime use as `ToRuntimeMessage`, never through `Message`.
- Never commit an unsanitized recording: run `scripts/sanitize_recording.py`
  before anything lands in `fixtures/real/`.
- `readable_text` (session reads), `searchable_text` (search index) and
  `last_text` (live lifecycle and recovery) must agree on what a turn said;
  recovery never guesses an answer from another turn.
- Trust comes from protocol metadata, never text: server-added context blocks
  are hidden by block metadata, and only `claude_fold`'s origin tag makes a
  user chunk a `TaskNotification`. Identical XML stays a prompt.
- A trailing `<noop/>` never streams; a reply that is only `<noop/>` is a
  silent turn. Live, stored and replayed folds must agree.
- A resent prompt with the same action id reopens its unanswered turn instead
  of showing twice. Only a user-issued `set_model` splits a turn.
- Decide what a new part is searchable as in `src/domain/model/search.rs`, by
  what its component shows before it is expanded.
- Many crates and the web client read `src/domain/model.rs` and
  `src/domain/ports.rs`; check callers before changing them.

## Checks

- After changing `src/inbound/wire.rs` or exported model types: `cargo run -p
  agent_fold --bin agent_fold_types` and commit the regenerated TypeScript,
  including `packages/sdk/generated/agent-fold/`.
- Fold a recording: `cargo run -p agent_fold --bin fold_jsonl -- <file>`.

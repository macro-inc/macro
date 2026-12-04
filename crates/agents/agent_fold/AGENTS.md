# agent_fold

## What it is

Core to the agent sessions feature: collapses an agent session's raw ACP/ARP
protocol log into the renderable message vocabulary every caller (harness,
web, exports) reads sessions through. The browser build is the
[`agent_fold_wasm`](../agent_fold_wasm/AGENTS.md) wrapper's cdylib.

## How it works

Raw log frames (`core/src/log.rs`) go in; `core/src/fold.rs` folds them, handling
lifecycle and speculative state, and always succeeds (unaccounted frames are
logged, not errored); `core/src/model.rs` renderable messages come out, exposed
to the browser via `inbound/src/wasm.rs`.

## Start here

- `core/src/fold.rs`: the fold itself — read its module doc first; it's
  total by design (see "Why this cannot fail") and never errors on read.
- `core/src/fold/convert.rs` + `turn.rs`: map image blocks into attachments,
  using source URLs or inline data; attach live image chunks to the user prompt
  and deduplicate attachments by URI during replay.
- `core/src/model/segment/code_execution.rs`: how code-mode calls read in
  conversations, independent of harness: internal code receipts expand into
  SDK activity rows, a run without them says only how far it got (its receipt's
  status marks a failed or cancelled program), and the
  agent's tool lookups (`DescribeCodeTools`, `ReadCodeDocs`, `SearchTools`,
  `LoadTools`) belong to no segment. People never see code wording.
- `core/src/model.rs`: the renderable vocabulary (`FoldedMessage`,
  `ToolStatus`, …) folds produce.
- `core/src/model/segment.rs`: activity rows for conversations. A row's
  `card` is what its step put in front of the person; only the call the
  harness presents for `execution.views.present` (`view_<id>`) carries one.
- `core/src/fold/tool_call.rs`: `view_detail` folds `DisplayResults` and
  the presented `PresentView` to `ToolDetail::View`, the `dynamic_ui::View`
  their result carries, decoded. Their arguments are the model's, streamed
  undecoded, and are never read.
- `core/src/log.rs`: the raw log vocabulary folds consume.
- `core/src/ports.rs`: `FoldedMessageRepo`, the driving port services call
  directly — there is no HTTP adapter; only the browser gets `inbound/src/wasm.rs`.
- `core/src/testing/fixtures.rs` + `core/fixtures/`: hand-shaped and sanitized real
  recordings shared by this crate's and downstream tests.

## Scope

- Owns: the fold, its model/log vocabularies, lifecycle and speculation
  folding, and the wasm/wire adapters that carry the model to the browser.
- Not here: per-harness quirks (Claude/Codex-specific normalization) →
  `crates/agents/claude_fold`, `crates/agents/codex_fold`.

## Boundaries

- Depends on: `agent_runtime_protocol` (schema only, `default-features =
  false` — no transport, which is what makes wasm possible).
- Used by: `agent_harness_service`, `agent_session`, `agent_harness`,
  `macrod`, `lexical_client`, `agent_changes`, `webhook`, and both
  harness-specific fold crates. Widely shared — check callers before changing
  `core/src/model.rs` or `core/src/ports.rs`.

## Recipes

- Add a new message/event kind: `core/src/log.rs` (raw shape) →
  `core/src/fold.rs` (fold logic) → `core/src/model.rs` (renderable type)
  → `inbound/src/wire.rs` if the browser needs it → `cargo run -p agent_fold_inbound
  --bin agent_fold_types` to regenerate the TypeScript contract.
- Debug a fold against a recorded session: `cargo run -p agent_fold_cli --bin fold_jsonl -- <path>.jsonl`.

`FoldedMessage::readable_text` flattens everything a reader can open, for
session reads (`ReadAgentSession`); `searchable_text` keeps only what the
collapsed transcript shows, for the search index: no thoughts, no work inside
tool calls, no question forms or answers, no error text behind a disclosure,
and no `<m-agent-context>` block a prompt hides (`stripAgentContext`). A new
part, tool kind or widget decides both in `core/src/model/search.rs`, by what
its component shows before it is expanded.

`FoldedMessage::last_text` supplies the same terminal prose to live lifecycle
signals and harness recovery from a persisted log. Keep these interpretations
aligned; recovery must never guess the answer from another turn.

`_macro/review_updated` frames project each review's newest saved revision
into `SessionMetadata.reviewRevisions`; they never touch messages or the turn.

Notification log frames open system turns without user messages. Their events
project into `SessionMetadata.notifications`, separate from message search and
exports. `SessionNotification` flattens the protocol’s tagged event enum into
its existing `kind`/`payload` wire shape; generated clients narrow payloads by
kind. Export with Specta’s phased format to retain optional error fields, and
keep deserialization compatible with existing flat rows. In notification-only
turns without tool activity, the fold holds back any tail that could still
become a trailing `<noop/>` (whitespace plus the tag or a prefix of it), so the
tag never streams. A reply that is only `<noop/>` is a silent turn
(`noop_turn`); lifecycle still reports it ending. A `<noop/>` ending prose is
dropped and the prose kept. A tag followed by more text, user turns and
tool-bearing turns keep the literal text. `close_turn` settles held text, so
live, stored and replayed folds agree.

Claude Code injects background-task reports (`<task-notification>`) as user
turns. `claude_fold` copies the transcript's `origin` to
`_meta.claudeCode.origin`; only that tag makes a user chunk a
`TaskNotification` agent part in the open turn. Untagged text, even identical
XML, stays a prompt.

Server-added invocation context is marked by the protocol’s block metadata.
Omit those blocks from user messages, including replay; preserve unmarked text
even when it contains agent-context tags.

A failed prompt's message is `agent_runtime_protocol`'s `failure_message`:
the error's message plus the readable detail in its `data` (a string, or a
`details`/`message` field), because ACP SDK runtimes answer every failure
with a bare `-32603 "Internal error"`. A `data` that is a `FailureNotice`
becomes the notice instead.

A prompt the harness resends after a failed delivery and reconnect carries
the same action id; `begin_turn` reopens the unanswered turn the first send
opened (`reopen_resent_turn`) instead of showing the prompt twice. Runtime
request ids restart per connection and never match this way.

Terminal failures remain `TurnState::Failed` until a new turn starts; the existing
session projection carries that state to list rows without loading transcripts.

## Checks

- `cargo test -p agent_fold_core --lib` and `cargo test -p agent_fold_inbound --lib`.
- `cargo check -p agent_fold_inbound -p agent_fold_cli --all-features --bins` for the exporter and native CLI.
- After changing `inbound/src/wire.rs` or exported `core/src/model.rs` types:
  `cargo run -p agent_fold_inbound --bin agent_fold_types` and commit the regenerated
  TypeScript: the web client's copy and the SDK's
  `packages/sdk/generated/agent-fold/`, which types
  `AgentSession.foldedLog()`.

## Gotchas

- Serializing a `Message` applies `redact_stored_frame` (`core/src/log.rs`): only
  allowlisted server-to-runtime methods keep their params, and session-opening
  requests keep an empty `mcpServers`. Deserialize raw frames for runtime use as
  `ToRuntimeMessage`, never through `Message`.
- A frame the fold can't account for is logged at `WARN` via `FoldError`, not
  returned as an error — `fold` must stay total (see `core/src/fold.rs` docs).
- `scripts/sanitize_recording.py` strips real-session fixtures before they
  land under `core/fixtures/real/`; never commit an unsanitized recording. Its
  shape pass is `crates/platform/secret_masking`'s (`secret_shapes` binary).
- A user-issued `set_model` closes the open turn so later agent output gets
  a new turn id and sorts below the control line. A `set_model` with no
  `user_id` is the session applying its own model (create/resume) and draws
  no line. `set_config_option` (mode, effort) does not split a turn.

## Related

- Skill: none dedicated; see `services/agent_harness_service` for how the
  fold is composed into the harness.

History loads correlate echoed event XML with original trusted prompt metadata;
never grant notification semantics from an XML prefix alone.

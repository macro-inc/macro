# search_processing_service (sps)

## What it is

Powers Search: owns the search-event pipeline that indexes calls, agent
sessions, documents, emails, channels and other entities into OpenSearch, and
exposes backfill HTTP routes for each.

## Start here

- `README.md`: the authoritative guide (architecture, Kafka delivery contract,
  email indexing fence, rollout, backfill routes). Read it before changing this.
- `src/domain/service.rs` + `src/domain/ports.rs`: `BackfillService`, the
  single contract for HTTP handlers.
- `src/inbound/kafka_consumer.rs`: live event decoding, ordering, commit, retry.
- `src/process/`: indexing logic shared by the SQS and Kafka adapters.
- `src/domain/email_index.rs`: the only writer of the `emails` index.
- `src/api/internal/backfill.rs`: backfill handlers (thin pass-throughs).

## Scope

- Not here: OpenSearch client and mappings → `crates/opensearch_client`;
  agent-session transcript assembly → `crates/folds/agent_fold`.

## Checks

- From the repo root, `SQLX_OFFLINE` unset:
  `cargo test -p search_processing_service --no-default-features --features processing,service`
- `cargo test -p agent_fold` and `cargo test -p opensearch_client`.
- With local OpenSearch on `localhost:9200`:
  `cargo test -p opensearch_client empty_index_accepts_both_authors -- --ignored`
  (creates and deletes only a scratch index).

## Gotchas

- Deploys never create OpenSearch indices or aliases; provision and verify them
  first (README "Agent-session indexing and rollout").
- Offsets commit on in-memory handoff, so a crash can lose events; backfills
  recover. A handler must return its error, never log and succeed, or a failure
  counts as indexed and is never replayed (`src/inbound/kafka_consumer/replay.rs`).
- Workers report every record they start and finish, once per delivery: a stop
  commits back to the first unstarted record (`src/inbound/kafka_consumer/offsets.rs`).
  Never rewind to a started record, or a poison record retries on every stop.
- Each lane (`email`, `live`) is its own group member; a topic added to
  `DeclaredMacroEvent` must join one lane's `declare_topics!`. A full worker
  channel stalls every topic in its lane, so never shard thread events by
  mailbox.
- `coalescible_reread_key` only takes event kinds whose handler rereads the
  entity's whole state; `changes_search_index` filters no-op events before any
  reread claim.
- Freshness metrics (`src/inbound/kafka_consumer/metrics.rs`) are the Search dashboard's
  contract: keep names, and tags closed sets (never ids). The autoscaling
  metric from `src/inbound/kafka_consumer/scaling.rs` is the contract with
  `infra/stacks/search-processing-service/service.ts`.
- Index channel messages and agent prompts through
  `parsers::message_text::with_pastes_as_content`, or `<m-paste>` text is lost.
- Every `emails` write goes through `EmailIndexService` with an `external_gte`
  version from its lease, reading the primary, never the replica. A refused
  write is `refused_stale`, not a failure; the index needs `gc_deletes` 15m.
- One-thread reindexes page by date and id, never offset, or a moved message
  shifts a page and one is skipped.
- Decide Trash/Junk/deleted from mailbox facts
  (`ParsedSearchMessage::excluded_from_search`), never labels: Outlook has no
  system labels.
- Inbox removal starts an OpenSearch delete task and follows it in the
  background (`src/process/email/mailbox_delete.rs`); never await it on a worker.
- Full-scan backfills page by UUID and can't find already-deleted ids; target
  ids, or use `POST /internal/backfill/deleted-chat-messages` (dry run unless
  `"dry_run": false`).
- Every backfill writer takes a `BackfillGate` permit
  (`src/domain/backfill_gate.rs`); never gate the live Kafka path or a function it
  shares.
- Run `POST /internal/backfill/email-attachment-status` only after the
  `is_email_attachment` mapping is applied and disk headroom checked (README
  "Email attachment status").

## Related

- Docs: [README](README.md) · Rules: `.agents/rules/rust/architecture.md`

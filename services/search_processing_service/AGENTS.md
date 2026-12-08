# search_processing_service (sps)

The search-event pipeline that indexes calls, agent sessions, documents,
emails, channels and more into OpenSearch, plus backfill routes. The
[README](README.md) is the authoritative guide (Kafka delivery contract, email
indexing fence, rollout, backfills): read it before changing this.

## Checks

- `cargo test -p search_processing_service --no-default-features --features processing,service`
- `cargo test -p agent_fold_core`, `cargo test -p opensearch_client`; with local
  OpenSearch on port 9200, `empty_index_accepts_both_authors -- --ignored`.

## Gotchas

- Deploys never create OpenSearch indices or aliases; provision them first.
- Offsets commit on in-memory handoff (a crash can lose events; backfills
  recover). A handler returns its error, never logs and succeeds, or the
  failure counts as indexed and is never replayed.
- Workers report each record they start and finish once per delivery; a stop
  commits back to the first unstarted record. Never rewind to a started one,
  or a poison record retries on every stop.
- Each lane (`email`, `live`) is its own group member; a topic added to
  `DeclaredMacroEvent` joins one lane's `declare_topics!`. A full worker channel
  stalls its lane: never shard thread events by mailbox.
- `coalescible_reread_key` takes only kinds whose handler rereads the whole
  entity; `changes_search_index` drops no-op events before any reread claim.
- Freshness metric names and closed tag sets (never ids) are the Search
  dashboard's contract; the scaling metric is the infra stack's.
- Cached Kafka watermarks survive reassignment; confirm unset positions with fresh fetch progress.
- A Word document with a live copy (DSS `live-word-blocks`, owner flag
  `docx-live-export`) is indexed from its paragraphs, `node_id`
  `block:<id>` (`DocxNodeId`); without one, from its converted PDF by page.
  The web reads both through `decodeDocxSearchNode`; change them together.
- Document reindexes await routed stale-chunk cleanup without forcing a
  refresh. Search visibility follows the index refresh interval; chunks added
  and removed within that interval can survive until a later reindex.
- Index channel messages and agent prompts through
  `with_pastes_as_content`, or `<m-paste>` text is lost.
- Every `emails` write goes through `EmailIndexService` with an `external_gte`
  version from its lease, reading the primary. A refused write is
  `refused_stale`, not a failure; the index needs `gc_deletes` 15m.
- One-thread reindexes page by date and id, never offset.
- Decide Trash/Junk/deleted from mailbox facts (`excluded_from_search`), never
  labels: Outlook has no system labels.
- Inbox removal follows its OpenSearch delete task in the background; never
  await it on a worker.
- Full-scan backfills can't find deleted ids; target ids, or use the
  `deleted-chat-messages` backfill (a dry run unless `"dry_run": false`).
- Every backfill writer takes a `BackfillGate` permit; never gate the live
  Kafka path or a function it shares.
- Run the `email-attachment-status` backfill only after the
  `is_email_attachment` mapping is applied and disk headroom checked.

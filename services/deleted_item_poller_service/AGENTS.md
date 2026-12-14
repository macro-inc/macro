# deleted_item_poller

EventBridge-scheduled Lambda that sweeps users' deleted chats, documents and projects older
than 30 days for permanent deletion, and deletes CRM Trash removals past their
`purge_after`. `src/handler.rs` runs `handle_chats`, `handle_documents`, `handle_projects`
and `handle_crm_trash` together (`tokio::join!`, so one kind's failure doesn't cancel the
others); each publishes purge events through `MacroEventBroker`, then queues deletion
(chats → `services/delete_chat_service`; documents → the delete document worker in
`services/document_storage_service`) or deletes directly (projects).

## Recipes

- New deletable entity type: a `handle_<entity>` joined into the `join!` → its domain
  crate's purge event type → a consumer. A kind whose trash can grow to millions follows
  `purge_expired_documents`: a keyset page over an index on the trash time and a per-run
  cap.
- Retention window: the 30-day cutoff each `handle_<entity>` computes.

## Checks

- `just rust-test -p deleted_item_poller`

## Gotchas

- Documents are purged at most `DOCUMENT_PURGE_LIMITS.run_cap` per run, in pages read
  through `idx_document_deleted_at_id`; a larger backlog drains over later runs. A document
  stays in trash until the delete worker removes it, so a cap above what that worker clears
  in four hours makes the next run queue the same documents again; the repeats fail in the
  worker and go to its dead-letter queue.
- A document is queued for deletion only after its purge event is delivered. Whatever fails
  stays in trash for the next run; a repeated purge event only removes the document from
  search again.
- CRM Trash removals are deleted at most `CRM_TRASH_PURGE_LIMIT` per run, oldest
  `purge_after` first; deleting a removal deletes its copies of the records, which were
  already gone from CRM.
- Lambda does not retry a failed run (`maximumRetryAttempts: 0` in
  `infra/stacks/deleted-item-poller/lambda.ts`): a retry would queue the documents the
  failed run had already queued. The next scheduled run picks up the rest.
- The Lambda has no trace exporter, so the run's span fields reach Datadog only on the
  `expired document purge run finished` log line.

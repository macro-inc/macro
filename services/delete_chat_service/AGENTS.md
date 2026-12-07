# delete_chat_handler

SQS-triggered Lambda that permanently deletes a chat already marked deleted, fed by
`services/deleted_item_poller_service`. `src/handler.rs` reads the `chat_id` message
attribute, checks `is_chat_deleted`, then calls `delete_chat`
(`src/service/db/delete_chat.rs`, which decides what a deletion cleans up).

## Checks

- `cargo test -p delete_chat_handler` (needs a local MacroDB); after query changes,
  `nix develop --command just rust prepare-db` from the repository root.

## Gotchas

- `handler.rs` fails (returns `Err`) unless the SQS batch holds exactly one record: the
  queue's batch size of 1 is part of this Lambda's contract, not an optimization.

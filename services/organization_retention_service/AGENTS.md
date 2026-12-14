# organization_retention_handler

Lambda that consumes `OrganizationRetentionQueue` messages, finds items older
than an organization's retention window (`src/service/db/get_violating_items.rs`)
and enqueues them on `DocumentDeleteQueue` / `ChatDeleteQueue`. Which
organizations run, and when, is decided by
`services/organization_retention_trigger_service`.

## Checks

- `just rust-test -p organization_retention_handler`

## Gotchas

- The handler requires exactly one SQS record per invocation (`src/handler.rs`):
  the queue's batch size must stay at 1 or the Lambda errors out.
- Only `"document"` and `"chat"` item types are recognized; other item type
  strings from `get_violating_items` are silently dropped from both delete
  lists.

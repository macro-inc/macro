# contacts_inbound

## What it is

Part of Contacts: the HTTP handlers, router, DTOs and swagger (feature
`axum`) and the SQS worker that ingests contact-affecting events (feature
`worker`), both driving `contacts_core`'s service.

## Start here

- `src/http.rs`: HTTP handlers, router, DTOs, swagger. `GET /contacts/search` and `GET /contacts/lists/{list}/members` share one per-user read budget (600 an hour).

- `src/worker.rs`: SQS worker that ingests contact-affecting events. It deletes a message only after it is processed; an unparseable one is left for the queue's redrive policy to move to `contacts-dlq-<stack>` after 5 receives. The local queue has no DLQ, so there it redelivers every 30 s. Each message is its own root span, `contacts.worker.process_message`, parented on the `traceparent` message attribute that `SqsContactsQueue` adds when it publishes (`src/trace_context.rs`); the poll loop has no span. Contacts spans and logs record counts, kinds, and message ids, never user ids (they are emails).

## Boundaries

- Depends on: `contacts_core`, `macro_authorization` (axum), `rate_limit`,
  `sqs_worker`.
- Used by: `services/contacts_service` and (with `picture-fanout`)
  `services/document_storage_service`, through the `contacts` facade.

## Recipes

- Change what triggers a contact update: `src/worker.rs` (SQS message
  parsing) → `contacts_core`'s `src/service.rs`.

## Checks

- `cargo test -p contacts_inbound`

- Trace handling lives in `src/trace_context.rs`; only the producer traceparent
  is adopted and account identifiers stay out of spans and logs.

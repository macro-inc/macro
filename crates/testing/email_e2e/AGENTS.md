# email_e2e

End-to-end suite for Email and Calendar: real `email_service` and
`pubsub_workers` (plus, on request, calendar, document storage, the search
indexer and `email_focus_worker`) run as processes against `gmail_emulator`
and `outlook_emulator`, each scenario with its own Postgres database, Redis
database and SQS queues. `src/stack_server.rs` serves stacks to the
[browser suite](../../../apps/web/tests/email-e2e/README.md).

## Gotchas

- `email_policy` exercises history through the outbox and population queue on
  both providers; legacy messages sent to backfill are forwarded. The `crm`
  scenario also verifies forwarding a legacy contact population.
- A new route, resolver, message type or provider method gets, in the same
  change, a scenario that reaches it or a reasoned `coverage/waivers.toml`
  entry; regenerate `coverage/entrypoints.tsv` with
  `cargo x email-coverage list`. Add a `coverage/proofs.tsv` row only after
  watching the scenario fail with the break in and pass with it out.
- Not in PR CI, and the default nextest profile skips this package.
- Search and Focus scenarios each share one consumer group: keep them in
  `tests/search.rs` and `tests/focus.rs`, serial in `.config/nextest.toml`.
- Kafka topics and document storage's consumer groups are shared by every
  scenario: never assert on what document storage does with Kafka events.
- Retries keep production timing: a failed queue message is redelivered after
  its 60 s visibility timeout, except a Gmail label write Gmail refuses or
  can't serve (backoff from about a second, doubling to a minute); Outlook
  backs a mailbox off for `Retry-After` (30 s without one). Give faults a
  short `Retry-After`; other Gmail fault scenarios take about a minute.
- `stack.provider_labels(&inbox)` and `stack.make_provider_label(&inbox, name)`
  read and make labels through the provider's API (`tests/journey_parity.rs`).
  Gmail pushes read labels only for one Macro lacks, else once in a
  five-minute window; `stack.end_label_catalog_window(&inbox)` ends it, so a
  Gmail rename or deletion lands with the next push and unlisted ids are
  forgotten. `stack.gmail().unlist_label(email, id)` unlists a label but
  leaves its id on messages, as Gmail does for some long-deleted labels.
- Only add to the harness's public surface. Link inboxes through
  `in_progress_user_link` and `POST /email/init`, not OAuth.
- Evidence keeps shapes, never content: a `KIND_KEYS` key only if every value
  is a kind name, covered in `src/evidence/test.rs`.
- Bind with `host::local_listener` and `host::free_port`, releasing a
  `ReservedPort` only when the service starts, or parallel stacks run out of
  ports. Logs land under `target/debug/email-e2e/`.

## Checks

- `just email-e2e [filter]` in `nix develop` with `EMAIL_E2E_SQS_URL`
  (ElasticMQ), `EMAIL_E2E_KAFKA_BROKERS`, `DATABASE_URL` and `REDIS_URI`;
  search adds `EMAIL_E2E_OPENSEARCH_URL`. New scenarios: `--stress-count 20`,
  then `just email-e2e-coverage --enforce`; `just email-e2e-browser` after
  `src/stack_server.rs` changes. Alerts:
  [CI guide](../../../docs/development/ci.md#email-end-to-end-suites).

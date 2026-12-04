# email_suppression_handler

SNS-triggered Lambda that processes SES bounce and complaint notifications and adds
selected recipients to the global blocked-email list. Policy and tests live in
`src/domain/`; `src/outbound/postgres.rs` calls the existing
`macro_db_client::blocked_email` helper, which owns lowercasing and the conflict-ignoring
bulk insert: keep its input order and duplicates.

## Checks

- `cargo nextest run -p email_suppression_handler --all-features -j 8`

## Gotchas

- Preserve serde and Debug shapes, including unused notification metadata.
- A present complaint subtype, even an empty string, takes precedence over feedback. Empty
  recipient lists still call the storage helper.
- Record errors are logged and processing continues; the Lambda returns success.
- Four transient-bounce subtypes keep their existing panic behavior, so later records
  can't run after that panic; the should-panic tests pin it.
- The raw-message and recipient telemetry is part of the behavior contract; don't change
  it while moving policy.

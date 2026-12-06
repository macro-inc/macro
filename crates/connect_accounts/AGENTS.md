# connect_accounts

## What it is

Customer accounts: keys, usage, the operator API, signup, email
verification, and the customer-key middleware (`customer_auth`, `meter`,
`require_verified_email`).

## Scope

- `domain::service::AccountsService` holds every rule; handlers parse, call it
  once, and map its outcome. Ports: `AccountRepository` (`connect_store`),
  `Mailer` (`connect_server`'s `SesMailer`). Operator auth → `connect_admin`; composition → `connect_server`.

## Frozen

- Routes, statuses, error codes, `connect_client::wire` JSON, port signatures,
  page bytes (`snapshots/`), the `/verify?token=` link.

## Deliberate exceptions

- Ports use `#[async_trait]`: they are `Arc<dyn ...>`.

## Logs

- Fields are opaque ids (UUIDs) and codes only: never an
  address, name, token, link, client secret, IP, or a provider's message.
  `test_logs::Logs` captures the log in tests to prove it.

## Checks

- `cargo nextest run -p connect_accounts`; `cargo check -p connect_accounts
  --no-default-features` (the domain has no axum or askama).
- Pages are askama `templates/` with the `text`/`attr` filters. A change to
  one: `INSTA_UPDATE=always cargo nextest run -p connect_accounts`, then read
  every changed `.snap`.

## Gotchas

- Whole-app tests of these routes live in `connect_server` (`accounts_test`,
  `signup_test`); `meter` counts unknown routes as `api_request`.

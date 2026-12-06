# connect_accounts

## What it is

Customer accounts: keys and usage, the operator API that provisions customers
(`/v1/operator/customers*`), self-serve signup, email verification, and the
customer-key middleware (`customer_auth`, `meter`, `require_verified_email`)
every protected route runs.

## Scope

- Owns: `domain` (`AccountRepository`, `Mailer` ports) and `inbound`.
- Not here: operator authentication → `connect_admin`; storage →
  `connect_store`; the router's composition → `connect_server`.

## Boundaries

- Depends on `connect_core`, `connect_site`, `connect_client`. The domain has no
  transport (`--no-default-features` builds without axum).

## Gotchas

- `meter` classifies routes by `connect_core::domain::routes`; a route added to
  the customer-key router is metered as `api_request` without more work.
- Whole-app tests of these routes live in `connect_server` (`accounts_test`,
  `signup_test`).

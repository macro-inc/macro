# agent_wake

## What it is

An agent teammate's wake id: one run of its brain, named by its runtime in
`x-macro-agent-session-id` (`WAKE_HEADER`) as a UUIDv7 from the last day, at
most five minutes ahead of the server's clock. Untrusted correlation; it
authorizes nothing.

## Scope

- The one parser (`WakeId::parse`, `WakeId::from_header`) and window
  (`WAKE_PAST`, `WAKE_FUTURE`) for the vault (`crates/accounts/passwords`) and
  teammate billing (`crates/billing/teammate_billing`, the brain gateways). No other
  crate defines its own.

## Checks

- `cargo test -p agent_wake`.

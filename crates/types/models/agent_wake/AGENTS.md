# agent_wake

An agent teammate's wake id: one run of its brain, named by its runtime in
`x-macro-agent-session-id` (`WAKE_HEADER`) as a UUIDv7 from the last day, at
most five minutes ahead of the server's clock.

## Gotchas

- Untrusted correlation; it authorizes nothing.
- This is the one parser (`WakeId::parse`, `WakeId::from_header`) and window
  (`WAKE_PAST`, `WAKE_FUTURE`) for the vault (`crates/passwords`) and teammate
  billing (`crates/billing/teammate_billing`, the brain gateways); no other crate
  defines its own.

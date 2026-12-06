# teammate_guest_protocol

## What it is

The typed protocol between agent_harness_service and the teammate guest daemon
on an agent teammate's computer: `GuestCommand`/`GuestOutcome` (`command.rs`),
the socket's frames (`frame.rs`), and the runtime bundle and update types both
sides share (`runtime.rs`; `hosted_runtimes` re-exports them). Design:
`docs/design/teammates-control-plane.md`, "The teammate guest daemon".

## Gotchas

- Dependencies stay serde, strum and url: the daemon builds musl-static on the
  agent image. Never depend on `hosted_runtimes` or `teammates_control` here.
- Commands without fields are empty struct variants, never unit ones, so
  `deny_unknown_fields` refuses a stray field.
- A new command needs a `Capability` and a case in `test.rs`'s `command`, which
  the round trip enumerates; the harness sends only what a guest's hello lists.
- A refusal is a typed reason (`AgentRefusal`, `RuntimeRefusal`), never text.
- Only removing or changing a shape bumps `PROTOCOL_VERSION` (the harness
  closes a guest it would misread). A new capability, with its commands and
  outcomes, does not: an unknown name decodes into `Capabilities::unknown`,
  which the harness records and never sends to.
  Version 4 removed `agent.deliver`'s `browserNetwork`; such a bump rolls out
  harness first, then an image upgrade.
- Credentials (`Environment`, a lease's `ProxyUpstream`), the bundle's presigned URL and a driver's name
  or note never appear in `Debug`; spans carry ids, versions and outcome
  kinds only.

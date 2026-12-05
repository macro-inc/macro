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
  A change to a frame's shape bumps `PROTOCOL_VERSION`, so the harness closes
  a guest it would misread.
- Credentials (`Environment`) and the bundle's presigned URL never appear in
  `Debug`; spans carry ids, versions and outcome kinds only.

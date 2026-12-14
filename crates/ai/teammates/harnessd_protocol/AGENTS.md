# harnessd_protocol

The wire types of `harnessd`, the agent sign-in daemon on a Macro computer: JSON
lines the control plane writes to it over `Fleet::exec`, and the lines it
answers with. Also the one `AgentProvider` enum, which `harnesses`,
`model_notifications` and the control plane re-use. The daemon is
[`harnessd`](../harnessd/AGENTS.md); the control-plane side is
`services/agent_harness_service/src/computers`.

## Checks

- `just rust-test -p harnessd_protocol`

## Gotchas

- harnessd and the control plane deploy separately (the image pins harnessd),
  so a field change must keep reading what the other side already sends.
- A new agent adds an `AgentProvider` variant, a value in the Postgres
  `agent_provider` enum, and its own optional field on `Response::SignedIn`.

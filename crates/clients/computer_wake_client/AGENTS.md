# computer_wake_client

## What it is

Belongs to agent teammates on Macro computers: the client a service uses to
wake the computer that runs an agent teammate for something it must hear
about (mail today), through agent_harness_service's internal route
`POST /internal/computers/agents/{user_id}/wake`. It also owns that route's
wire types, which the harness uses as they are.

## Start here

- `src/lib.rs`: `ComputerWakeClient::wake_agent`, `WakeCause`,
  `AgentWakeOutcome`, and the request and response bodies.
- `src/test.rs`: the client against a fake harness.

## Scope

- Owns: the wake request, its internal-key auth, trace headers and timeouts.
- Not here: deciding whether and how to wake →
  `services/agent_harness_service/src/computers/agent_wake.rs` and
  `crates/agents/hosted_runtimes` (`Operator::wake_agent`). Messages and mentions
  don't use this client: the harness consumes `macro.messages` itself.

## Boundaries

- Depends on: `agent_harness_service_url` (`AgentHarnessServiceUrl`), `macro_auth`
  (the internal key header), `macro_tower_layers` (trace headers).
- Used by: agent_harness_service (wire types), the email service's mailbox
  wakes.

## Checks

- `cargo test -p computer_wake_client`

## Gotchas

- Errors drop their URL (`without_url`): the path names the agent by email.
- The route answers 202 without waiting for the computer's macrod; a caller
  never retries for `waiting`, which the operator's overcommit pass retries.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`,
  `.agents/rules/observability.md` · Docs: `docs/architecture/macro-computers.md`

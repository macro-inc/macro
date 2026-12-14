# hosted_runtimes_core

The domain: models, ports and services. No I/O. Family guide: [`hosted_runtimes`](../AGENTS.md).

## Map

- `agent`: A computer that runs an agent teammate.
- `agent_redelivery`: Re-handing a running agent teammate its environment, for an operator.
- `channel_admin`: An operator's release channel commands (`teammates_admin channels`, through agent_harness_service's internal r…
- `claude_sign_in`: Warning a team before its computer's Claude sign-in runs out.
- `enrollment`: What a computer reads at first boot to join Macro.
- `fakes`: In-memory fakes of the ports, for domain tests.
- `ids`: Typed identities at computer domain boundaries.
- `image`: The image a computer's root disk is built from, and how its disk quota splits between that root disk and the d…
- `image_upgrade`: Rolling a new guest image onto existing computers (an operator's image upgrade).
- `lifecycle`: The pure lifecycle: `transition(state, event, context) -> Result<(state, effects), Rejected>`.
- `models`: Computers, hosts, purchases and what the team sees.
- `moves`: Moving a computer to another host (a host's retirement, the move between providers).
- `operator`: The control plane: carries out fleet effects, fires timers, reconciles the fleet with the rows and turns macro…
- `overcommit`: How much a host may run, from its hardware, its per-host overcommit settings and the memory it actually uses.
- also: `ports`, `release_channel`, `release_rollout`, `rollout`, `runtime_release`, `runtime_update`, `service`, `setup`, `spec`, `usage`, `telemetry`

## Checks

- `just rust-check -p hosted_runtimes_core --no-default-features` verifies the daemon's schema-free build.

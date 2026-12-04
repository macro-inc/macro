# resources

Shared Pulumi AWS building blocks for service stacks (gateway target groups, queues,
storage, ECS defaults, alarms, telemetry sidecars), exported from `src/index.ts`. Some older
helpers remain for legacy stacks; new services follow the gateway and Doppler patterns in
`docs/development/infrastructure.md`.

## Checks

- From `infra/`: `bun run check` and Biome on changed files.
- After changing Datadog key wiring: `bun run test:telemetry` (also in `check`)
  runs dev/prod ECS resource tests and Lambda extension tests in separate processes.

## Gotchas

- `src/resources/datadog.ts` wires the one existing Datadog key; never create a
  parallel secret. `shared/src/datadog.ts` looks up its metadata only when a
  consumer requests the ARN, so importing shared helpers needs no Datadog access.
- Pass `DD_API_KEY` through ECS container `secrets` and FireLens `apikey` through
  `logConfiguration.secretOptions`. `DopplerEcsEnvironment` grants the execution
  role access to that specific ARN. Lambda extensions use the same
  `DATADOG_API_KEY_SECRET_ARN` export with their own scoped role grant.

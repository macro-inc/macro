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
  parallel secret. Importing the resources barrel evaluates its Datadog ARN
  export and performs a metadata lookup, even for unrelated resource helpers.
  The getter in `shared/src/datadog.ts` is lazy; importing only the shared package
  needs no Datadog access.
- Pass `DD_API_KEY` through ECS container `secrets` and FireLens `apikey` through
  `logConfiguration.secretOptions`. `DopplerEcsEnvironment` grants the execution
  role access to that specific ARN. Lambda extensions use the same
  `DATADOG_API_KEY_SECRET_ARN` export with their own scoped role grant.

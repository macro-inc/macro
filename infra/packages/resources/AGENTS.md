# resources

Shared Pulumi AWS building blocks for service stacks (gateway target groups, queues,
storage, ECS defaults, alarms, telemetry sidecars), exported from `src/index.ts`. Some older
helpers remain for legacy stacks; new services follow the gateway and Doppler patterns in
`docs/development/infrastructure.md`.

## Checks

- From `infra/`: `bun run check` and Biome on changed files. After changing Datadog key
  wiring: `bun test stacks/notification-service/retention.test.ts`.

## Gotchas

- `src/resources/datadog.ts` wires the one existing Datadog key: never create a parallel
  secret. `DATADOG_API_KEY_SECRET_ARN` lets extensions fetch it without copying its value
  into runtime env; grant only that secret ARN to consumers that fetch it themselves.

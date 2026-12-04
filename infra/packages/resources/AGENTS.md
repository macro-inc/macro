# resources

## What it is

Shared Pulumi AWS building blocks used by service stacks: gateway target groups,
queues, storage, ECS defaults, alarms, and telemetry sidecars.

## Start here

- `src/index.ts`: exported components and helpers.
- `src/resources/datadog.ts`: ECS telemetry sidecars and the existing Datadog
  secret ARN, looked up lazily as metadata in `shared/src/datadog.ts`. Sidecars use
  container `secrets`; FireLens consumers use `logConfiguration.secretOptions`.
  `DopplerEcsEnvironment` grants the execution role access to that ARN; Lambda
  extensions use the same ARN with their own role grant.

## Checks

- From `infra/`: `bun run check` and Biome on changed files.
- Changes to Datadog key wiring: run `bun run test:telemetry` (also in `check`)
  for dev/prod ECS resource tests and Lambda extension tests in separate processes.

## Gotchas

- Do not create a parallel Datadog secret. Grant only the specific secret ARN
  to consumers that fetch the key themselves.
- Reuse the gateway/Doppler patterns in `docs/development/infrastructure.md`;
  some older exported helpers remain for legacy stacks, not new services.

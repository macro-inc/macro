# search-freshness-probe stack

ECS service for `services/search_freshness_probe_service`: one task that acts
as the probe user through the public gateway. Nothing calls it (no load
balancer, gateway route or service URL), its task role has no AWS permissions,
and egress is 443 only.

Config: Doppler project `search-freshness-probe` (`dev`, `prd`) holds
`PROBE_USER_API_KEY`, the key of the environment's dedicated probe user; this
stack writes nothing to Doppler. Prod runs no task until `RUNS_IN_PROD` in
`service.ts` is set.

Checks, from `infra/`: `bun run check`,
`bunx biome check stacks/search-freshness-probe`.

## Gotchas

- One task, replaced stop-first (`deploymentMinimumHealthyPercent: 0`): two
  probes would rename the same fixtures and report each other's titles as
  misses. The 90 s stop timeout lets shutdown finish a write and delete what
  the probe made.
- No ECS container health check: the runtime image has no HTTP client. The
  `search-probe-silent` monitor notices a probe that stops.
- Deploys need the `doppler-projects` stack applied first:
  `DopplerEcsEnvironment` reads `/doppler-sync/search-freshness-probe/<stack>`.
- Once it runs in prod, set `PROBE_RUNS_IN_PROD` in
  `infra/stacks/monitoring/monitors/search-freshness.ts` so its heartbeat
  monitor exists, and add `search-probe-silent` to both monitor lists in
  `infra/stacks/monitoring/routing.test.ts`.

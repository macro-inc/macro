# whatsapp-session-service stack

## What it is

ECS service for `services/whatsapp_session_service`: personal WhatsApp linked
devices, one outbound websocket per account, leased between replicas with
Postgres advisory locks. Nothing calls it: no load balancer, gateway route or
service URL. Egress is 443 (WhatsApp, AWS APIs, Datadog) and 5432 (MacroDB).

## Start here

- `service.ts`: KMS key, security group, task definition, rolling deployment.
- `infra/stacks/monitoring/monitors/whatsapp-session.ts`: its Datadog
  monitors and the telemetry they expect.

## Checks

From `infra/`: `bun run check`, `bunx biome check stacks/whatsapp-session-service`.

## Gotchas

- Doppler project `whatsapp-session-service` holds only `DATABASE_URL`, the
  MacroDB **instance** endpoint (`macro-db-<stack>`), never the RDS Proxy:
  advisory locks and `LISTEN` need one Postgres session, and the proxy
  multiplexes and closes idle clients, silently dropping every lock.
- Keep the lock connection outside transactions: MacroDB's
  `idle_in_transaction_session_timeout` is 5 minutes.
- The KMS alias `alias/whatsapp-session-service-<stack>` is computed by the
  service (`SessionKmsKey` in `services/whatsapp_session_service/src/config.rs`)
  and created by `service.ts`; a test checks they agree.
- The key answers only calls whose encryption context has
  `macro:purpose = whatsapp-session` (`crates/whatsapp_store_pg/src/kms.rs`);
  changing it strands every stored session.
- Budget connections: each replica holds its pool plus the lock connection,
  doubled during a deploy (`maximumPercent: 200`).
- `stopTimeout` is Fargate's 120 s maximum and the sidecars match it so the
  drain's logs and spans ship; the drain must finish inside 120 s.
- Egress allows only 443, so the FireLens Datadog output sets `TLS on` and
  `Port 443`; Fluent Bit's default (HTTP on 80) drops every log.
- No container health check (the image has no HTTP client): a replica that
  loses its lock connection must exit non-zero.
- No autoscaling: replicas own accounts, so scaling in forces takeovers.
  `desiredCount` is 2 in prod (deploys hand leases over) and 1 in dev. Prod
  deploys with each release (`.github/workflows/release-production.yml` →
  `.github/workflows/deploy_all_services.yml`, after MacroDB migrations).
- Apply the `doppler-projects` stack first: `DopplerEcsEnvironment` reads
  `/doppler-sync/whatsapp-session-service/<stack>`.
- To stop all WhatsApp traffic, scale the ECS service to 0; the next deploy
  restores `desiredCount` (runbook in `services/whatsapp_session_service/AGENTS.md`).

## Related

- `.agents/rules/infra/pulumi.md`, `.agents/rules/config-and-service-urls.md`
- [WhatsApp linked devices](../../../docs/architecture/whatsapp-linked-devices.md),
  [infrastructure guide](../../../docs/development/infrastructure.md)

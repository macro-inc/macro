# whatsapp-session-service stack

ECS service for `services/whatsapp_session_service`: one outbound websocket
per linked WhatsApp account, leased between replicas with Postgres advisory
locks. Nothing calls it (no load balancer, gateway route or service URL).
Egress is 443 (WhatsApp, AWS APIs, Datadog) and 5432 (MacroDB).

## Gotchas

- Doppler project `whatsapp-session-service` holds only `DATABASE_URL`, the
  MacroDB **instance** endpoint (`macro-db-<stack>`), never the RDS Proxy:
  advisory locks and `LISTEN` need one Postgres session, and the proxy
  multiplexes and closes idle clients, silently dropping every lock.
- Keep the lock connection outside transactions: MacroDB's
  `idle_in_transaction_session_timeout` is 5 minutes.
- The KMS alias `alias/whatsapp-session-service-<stack>` is computed by the
  service (`SessionKmsKey`) and created by `service.ts`; a test checks they
  agree. The key answers only calls whose encryption context has
  `macro:purpose = whatsapp-session`; changing it strands every stored
  session.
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
  deploys with each release, after MacroDB migrations.
- Apply the `doppler-projects` stack first: `DopplerEcsEnvironment` reads
  `/doppler-sync/whatsapp-session-service/<stack>`.
- Scaling to 0 stops all WhatsApp traffic; the next deploy restores
  `desiredCount` (runbook in the service's `AGENTS.md`).

## Checks

From `infra/`: `bunx biome check stacks/whatsapp-session-service`.

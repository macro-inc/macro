---
description: "Pulumi changes follow the current ECS/gateway/Doppler pattern, and agents never deploy."
paths:
  - "infra/**"
  - ".github/services-config.json"
  - "**/wrangler.toml"
  - "**/wrangler.jsonc"
globs: "infra/**,.github/services-config.json,**/wrangler.toml,**/wrangler.jsonc"
alwaysApply: false
---

# Pulumi and deploys

Read the [infrastructure guide](../../../docs/development/infrastructure.md)
before changing a stack.

- Never run `pulumi up`/`destroy`, `wrangler deploy`/`secret put`, or dispatch a
  deploy workflow unless the user asked for that deploy in this conversation.
  `pulumi preview` is fine.
- Copy the current pattern (`calendar-service`, `lexical-service`): gateway
  `ServiceTargetGroup` with a unique `GATEWAY_PRIORITIES` entry,
  `DopplerEcsEnvironment`, `EcrImage`, Fargate with the circuit breaker. Not
  per-service ALBs, raw `aws.sqs.Queue`, or `createServiceRole`.
  The one exception is a service that must never be reachable through the
  gateway: the `openbao` stack's account vault sits in the `macro-openbao`
  account behind an NLB and PrivateLink, and dev's legacy vault behind its own
  internal ALB.
- `connector-service` is off the gateway too: its own VPC per stack, an NLB
  and PrivateLink for the private API (agent harness and DSS only), and a
  WAF-fronted ALB serving only `/connect/*`, `/v1/oauth/*`, `/installed` and `/health`.
- `MacroConfig` sees only `APP_SECRETS_JSON` in ECS: values infra produces go
  into Doppler, not container `environment:`.
- Secrets live in the service's Doppler project, nowhere else. Don't create
  Secrets Manager secrets by hand or reference them from Pulumi config; that is
  the old pattern. Never put a resolved `secretString` in an env var.
- Exception: `connector-service` keeps vendor OAuth client secrets out of the
  shared Doppler workspace in `connector/<stack>/provider/<id>` Secrets Manager
  secrets its stack creates empty (task role and break-glass only), filled out
  of band, never from Pulumi config.
- Generated files (`.github/kafka-cluster-topics.json`, workspace closures) are
  regenerated with `cargo x`, never hand-edited.
- New queues or buckets also go in `xtask_local`'s `resources.rs`.

Check: `bun run --cwd infra check` and Biome pass; a new stack is listed in
`services-config.json` or deliberately manual.

# connector-service stack

The connector service: one program, stacks `dev` and `prod` that differ only in data
(`Pulumi.<stack>.yaml`). Ops, outputs and the migration step: `README.md`; deploys:
[the Pulumi rule](../../../.agents/rules/infra/pulumi.md).

Off the gateway pattern on purpose: the credential holder gets its own VPC, Macro reaches
its private API only through one PrivateLink endpoint (an NLB; harness and DSS only), and
the internet sees only the hosted pages, through an ALB behind WAF.

## Checks

- From `infra/`: `bun run test:connector-service` (mocks are global: a process per file)
  and `bunx biome check stacks/connector-service`.

## Gotchas

- Sizes, counts, retention and protections are constants (`constants.ts`), never stack
  config; `settings.test.ts` pins the config key set. Never branch on the stack name.
- Public hostnames are config, primary first; one certificate covers them all. The stack
  makes their validation records only, never the hosts' own records (a cutover step).
- Never reorder `ZONES` or rename the NAT EIPs (`protect`): vendors allowlist them.
- The consumer endpoint's group (shared VPC) is the private API's access control; the
  NLB skips its inbound rules for PrivateLink traffic.
- The migration (`migrate/run-migration.sh`) runs before every service update; keep it
  the service's `dependsOn`. It needs only `ENVIRONMENT` and `CONNECTOR_DATABASE_URL`.
- Audit events (`target` `connector.audit`) reach the audit group through the log
  router's config in `service.ts`; renaming the service container breaks its `Match`.

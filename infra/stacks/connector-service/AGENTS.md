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
  config; `settings.test.ts` pins the config key set. Never branch on the stack name
  (the one exception: `readSettings` refuses dev-only keys on every stack but `dev`).
- Public hostnames are the OAuth identity hosts (`ConnectorPublicUrl` first, then the
  legacy host; `settings.test.ts` reads the Rust table). One certificate covers them all.
  The stack makes no record for them: their own are a cutover step, and their
  validation records belong to the old Macro Connect stack (README, Public edge).
- Additive dev deploy (README): dev-only keys (`DEV_ONLY_KEYS` in `settings.ts`: served
  host, tunnel group and host, `devtest-` token keys, `writeCallerConfig`) are refused on
  every stack but `dev` and absent from `Pulumi.prod.yaml`. Only the served host
  (`ConnectorHostedUrl`'s dev host) gets `macro.com` records. Never add a rule to an
  existing security group. A `devtest-` key verifies only `macro|*@example.com` users.
- The stack is the single source of its callers' config: it writes the token key ID and
  the events signing secret into the harness's and DSS's Doppler projects (`doppler.ts`).
- Never reorder `ZONES` or rename the NAT EIPs (`protect`): vendors allowlist them.
- The consumer endpoint's group (shared VPC) is the private API's access control; the
  NLB skips its inbound rules for PrivateLink traffic.
- The migration (`migrate/run-migration.sh`) runs before every service update; keep it
  the service's `dependsOn`. It needs only `ENVIRONMENT` and `CONNECTOR_DATABASE_URL`.
- Audit events (`target` `connector.audit`) reach the audit group through the log
  router's config in `service.ts`; renaming the service container breaks its `Match`. A
  `RUST_LOG` in Doppler must keep `connector.audit=info` (plain `info` does), or the audit
  group silently stops receiving records.
- Vault and token key policies carry explicit denies (`keys.ts`, pinned by `keys.test.ts`);
  the vault's required context keys are read from the Rust vault's test. Admins are
  `connector-service:deployPrincipalArn` and the `ConnectorBreakGlass` permission set.
- Provider secrets are created empty (never a `SecretVersion`); `PROVIDER_SECRET_IDS` must
  equal `secrets.example.json`'s providers. Never encrypt them with the vault key.

# macro-connect stack

Macro Connect's own ECS service, load balancer, Postgres 17 database, grant
KMS key and runtime secret (Pulumi project `macro-connect`, stacks `dev` and
`prod`). It reads Macro's VPC and the `macro.com` Route 53 zone, and never
changes shared security groups.

## Exceptions to the [Pulumi rule](../../../.agents/rules/infra/pulumi.md)

- Its own ALB, not the gateway: vendors hold its callback URLs.
- Its own database and migrations, run by the service at startup.
- The runtime secret is the Secrets Manager secret this program composes
  (`APP_SECRETS_JSON`), not Doppler: half of it is infra output and the rest
  is vendor credentials in encrypted stack config.
- `@pulumi/aws`, `@pulumi/awsx` and `@pulumi/random` are pinned to the
  versions its state was written with; bump only with a preview that
  replaces nothing.
- No shared components (`EcrImage`, `ServiceTargetGroup`): wrapping a
  resource changes its URN. Imports nothing from `infra/packages` but
  `prebuilt-dockerfile.ts`, which imports nothing.

## Gotchas

- Deploys are off here until cutover: `deploy_enabled: false` in
  `services-config.json`, and `deploy-pulumi-stack.yml` refuses the stack.
  macro-connect's own repository deploys it meanwhile.
- Never change the image's `imageName`: it is the name awsx derived from the
  old build context, and a new name deletes from ECR the image the previous
  task definition pulls.
- `restore` is made and destroyed by the restore rehearsal script; never
  preview or select it by hand. `Pulumi.*.yaml` are macro-connect's, byte for
  byte less two removed dev keys; never `pulumi config set` here.
- `dev` serves `connect.dev.macro.com` and the old host as `legacyHost`;
  `prod` requires `publicHost`. Each stack needs `vpcId`, `publicSubnetIds`
  and `privateSubnetIds`.
- Live `own_app` credentials go in encrypted `ownAppCredentials` (keyed by
  app id, `clientId` and `clientSecret`, plus `retired`: earlier clients whose
  grants still refresh with them); the secret carries them both as per-app
  keys (`<APP>_RETIRED_CLIENTS` for `retired`) and as
  `CONNECT_OWN_APP_CREDENTIALS`. Customers go in
  encrypted `customers` (`{ name, key, origins }`), seeded at startup.
- The container's plain `environment` holds `ENVIRONMENT` and
  `OTEL_TRACES_SAMPLER=always_off` for `macro_entrypoint`. Today's binary
  ignores the first and stops sampling spans on the second; no collector
  receives them either way. Everything else goes in the runtime secret.

## Checks

- `bun run --cwd infra check`; from `infra/`, `bunx biome check stacks/macro-connect`
- `nix build .#deploy-service-binaries-macro-connect`

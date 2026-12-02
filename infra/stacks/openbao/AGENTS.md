# openbao stack

## What it is

Hosted OpenBao for Passwords, one stack per environment (`dev`, `prod`). Every
environment runs the account vault in the `macro-openbao` account: a Raft
cluster of EC2 nodes on EBS behind an NLB that DSS reaches through PrivateLink,
with hourly Raft snapshots to an Object-Locked S3 bucket. Environments differ
only in stack config. Dev also still runs the legacy vault, a Fargate task with
Raft on EFS in the main account's shared VPC behind an internal ALB, which
serves DSS until dev moves over (`openbao:legacyVault`). `README.md` is the operations
guide; [the Pulumi rule](../../../.agents/rules/infra/pulumi.md) covers deploys.

## Start here

- `index.ts`: the program: the JWT signing key, the `AccountVault`
  component, and the legacy vault where `openbao:legacyVault` is `true`.
- `legacy-vault.ts`: the legacy vault (dev only, by config).
- `vault.ts`: the account vault in the OpenBao account, plus its main-account
  pieces (PrivateLink endpoint, hostname and certificate validation records,
  logs destination).
- `node-tls.ts`: the per-vault CA and the node certificate, whose key goes to
  an SSM SecureString.
- `alarms.ts`: the in-account alarm topic, CloudWatch alarms and EventBridge
  rules.
- `seal-key.ts`: the multi-Region seal key, its replica, and the key
  administration statement every key here starts with.
- `snapshots.ts`: the Raft snapshot bucket, its key, and their replicas.
- `topology.ts`: the account vault's stack config (`openbao:nodeCount`,
  `instanceType`, `hostname`, `vpcCidr`, `replicaRegion`,
  `snapshotRetentionDays`, `legacyVault`), validated.
- `node-bootstrap.ts`: a node's user data and its systemd units (volume, TLS,
  Docker, the server, the launch hook, the hourly snapshot timer).
- `account.ts`: the OpenBao account ID and the one provider for it
  (`openbaoAccount`). Every file creating resources there imports it.
- `network.ts`: the replacement's VPC and AWS endpoints.
- `constants.ts`: names and ports both vaults share.
- `jwt-signing-key.ts`: the KMS key DSS signs its ES256 OpenBao logins with, in
  the OpenBao account.
- `server-config.ts`: the server HCL, legacy and per node. Keep its request duration, Raft layout
  and audit device in step with the Passwords local OpenBao config.
- `image/Dockerfile`: our image, upstream OpenBao plus the AWS KMS seal plugin.

## Checks

From `infra/`: `bun run check` (or `bun run test:openbao`), `bunx biome check
stacks/openbao`. Previews and deploys run only from `deploy-openbao.yml`: the
OpenBao-account provider reads the `openbao` AWS profile that workflow writes
from its OIDC session, and nothing outside it can assume into that account.
Run each `*.test.ts` in its own `bun test` process, as `test:openbao` does: they
set Pulumi mocks and module mocks globally. `vault-prod.test.ts` runs the
account vault with prod's settings. `tsc` skips test files.

## Gotchas

- Legacy vault: never let two tasks open the Raft volume. Keep the
  stop-then-start deployment (`minimumHealthyPercent: 0`, `maximumPercent:
  100`). Replacing a task briefly interrupts service for that vault.
- Never branch on the stack name; a difference between environments is a
  `topology.ts` setting in `Pulumi.<stack>.yaml`.
- Every setting in `topology.ts` is required in every `Pulumi.<stack>.yaml`;
  no defaults and no opt-in pieces. `openbao:replicaRegion` fixes where the
  seal and snapshot key replicas live: changing it replaces protected keys,
  which blocks the deploy, so decide it before an environment's first `up`.
- Snapshot buckets keep Object Lock in governance mode and the bucket policy
  that lets only break-glass bypass it or delete versions. Never grant a node
  more than `s3:PutObject`/`s3:AbortMultipartUpload` under `raft/`, and keep
  the S3 gateway endpoint's write statement to that one bucket.
- The snapshot timer logs `SNAPSHOT_SAVED_MESSAGE`; the snapshot age monitor
  in `infra/stacks/monitoring/monitors/openbao.ts` counts it. Rename both or
  neither.
- Account vault nodes are rolled by hand, one at a time (README "Rolling the
  nodes"). Never let Pulumi replace node instances or groups: don't rename a
  group, reorder or remove `ZONES`, or move a volume's zone. Node volumes are
  `protect` + `retainOnDelete`. Never replace a node's network interface: its
  address is the node's Raft address.
- Each node has its own role, which may attach only its own volume and
  interface; keep attach permissions per node. Setup belongs in the
  `openbao-setup` unit, which runs on every boot, so keep it idempotent.
- The seal key's administrators are the deploy role and break-glass only; keep
  `kms:CreateGrant` and data-plane actions out of that statement.
- The seal key policy names the node roles, which KMS resolves to their unique
  IDs. Renaming or re-pathing a node role recreates it without changing the
  policy text, so the node loses the key: put the policy again after such a
  change.
- Node addresses live in `.8`–`.15` of each subnet, reserved for them
  (`SubnetCidrReservation`); anything new that takes subnet addresses waits for
  `network.ready`.
- Nothing secret goes in user data (anyone who can describe the instance reads
  it); the node TLS key comes from its SSM SecureString. Keep the AMI pinned by
  ID and instance types x86_64 Nitro.
- The seal key policy is the only grant on that key; don't add IAM policies for
  it. Losing the key makes every backup unreadable, so it stays `protect` +
  `retainOnDelete`.
- The legacy health check asks for `uninitcode=200` so the first deploy
  settles before init (ALB matchers stop at 499). The account vault's asks for
  `standbyok=true` only, and its groups use EC2 health, so an uninitialized or
  sealed node leaves rotation without being replaced.
- The JWT key lives in the OpenBao AWS account behind the `openbaoAccount`
  provider (the `openbao` profile); never create it with the default (main-account)
  provider. Only the document storage task role may `kms:Sign` with it, and only
  `ECDSA_SHA_256`; the OpenBao account's root administers it without signing.
  Never grant another principal. It is `protect` + `retainOnDelete` because every
  namespace trusts its public key. The DSS role's identity half lives in
  `infra/stacks/openbao-ci`, applied by hand; never add an `aws.iam.RolePolicy`
  or any other write to the DSS role here, because CI deploys this stack.
- The `openbao` Doppler project has a dev config only and is created by hand.
  Don't add it to `doppler-projects`, which would also create `prd`. Prod's
  recovery shares never go to Doppler, and its root token is revoked.
- The stack is not in `services-config.json`; deploys are manual, through
  `deploy-openbao.yml`, whose `env` choice lists one entry per
  `Pulumi.<env>.yaml` (`deploy_openbao.rs` in `xtask_workflows`).
- OpenBao 2.7 has no built-in AWS KMS seal. `image/Dockerfile` copies the
  `kms-aws` plugin from its digest-pinned image into `/usr/lib/openbao/plugins`;
  `server-config.ts` runs it by `command` and checks its sha256. Never turn on
  `plugin_auto_download` or pull anything at runtime: the server needs only AWS
  APIs. On a version bump, update the image digests in the Dockerfile and the
  linux_amd64 sha256 from the official openbao/openbao-plugins release together.
- No `withTelemetry`: its sidecars pull from Docker Hub and public ECR and send
  to Datadog and Grafana over the internet. Logs use the `awslogs` driver into
  the `openbao` log group, which the shared Firehose forwards to Datadog.
- Task egress is still HTTPS to `0.0.0.0/0`: the shared VPC (dev and prod)
  routes through a NAT and has no interface endpoints, and adding private-DNS
  endpoints there would reroute every prod service. Don't add those here; the
  lockdown comes with OpenBao's own VPC (README "Network").
- The ALB admits only the document storage service and the OpenBao task's own
  security group (the operator SSM tunnel, README "Operator tunnel"). Never add
  CIDR ingress.
- In `vault.ts`, every resource on the vault side passes the OpenBao account
  provider and the component as parent. Main-account pieces use the default provider. Each IAM role gets
  `path: ROLE_PATH` and `permissionsBoundary`, and each name includes the
  environment: the deploy role can create nothing else. Never add an internet
  or NAT gateway (the SCPs deny them anyway) or a `0.0.0.0/0` rule; a new AWS
  API a node calls gets an endpoint in `network.ts`. Keep the endpoints'
  `aws:PrincipalAccount` policies and the DNS firewall's AWS-only allowlist:
  they stop data leaving through another account's credentials or through DNS.
- DSS's PrivateLink endpoint admits only the document storage service. The NLB
  skips its own inbound rules for PrivateLink traffic, so that endpoint's
  security group is the control.
- PrivateLink zones match by zone ID (`ZONES` in `network.ts`). Zone names
  differ between accounts.

# openbao stack

Hosted OpenBao for Passwords, one stack per environment (`dev`, `prod`), differing only in
stack config. Each runs the account vault in the `macro-openbao` account (`vault.ts`: EC2
Raft nodes on EBS, an NLB DSS reaches over PrivateLink, hourly snapshots to an Object-Locked
bucket). Dev also still runs the legacy vault (`legacy-vault.ts`: Fargate, Raft on EFS,
internal ALB in the shared VPC) until DSS moves over (`openbao:legacyVault`). Ops:
`README.md`; deploys: [the Pulumi rule](../../../.agents/rules/infra/pulumi.md).

## Checks

- From `infra/`: `bun run test:openbao` (mocks are global: a process per file;
  `vault-prod.test.ts` runs prod's settings) and `bunx biome check stacks/openbao`.
- Only `deploy-openbao.yml` can assume into the OpenBao account to preview or deploy (the
  stack is not in `services-config.json`); its `env` choice lists one entry per
  `Pulumi.<env>.yaml` (`deploy_openbao.rs` in `xtask_workflows`).

## Gotchas

- Never branch on the stack name. Every `topology.ts` setting is required in every
  `Pulumi.<stack>.yaml`. `openbao:replicaRegion` replaces protected keys if changed:
  decide it before an environment's first `up`.
- Legacy: never let two tasks open the Raft volume (keep stop-then-start). Its ALB admits
  only DSS and the task's group; no CIDR ingress or interface endpoints in the shared VPC.
- Nodes are rolled by hand (README "Rolling the nodes"). Never let Pulumi replace node
  instances, groups, volumes or interfaces (an interface's address is a Raft address):
  don't rename groups, reorder `ZONES` or move a volume's zone. Volumes, the seal key and
  the JWT signing key are `protect` + `retainOnDelete`.
- Each node's role attaches only its own volume and interface and may only
  `s3:PutObject`/`s3:AbortMultipartUpload` under `raft/` of its snapshot bucket (governance
  Object Lock; only break-glass bypasses it). `openbao-setup` runs every boot: keep it
  idempotent. The snapshot timer's `SNAPSHOT_SAVED_MESSAGE` feeds the monitoring stack's
  snapshot-age monitor: rename both or neither.
- The seal key's policy is its only grant (admins: deploy role, break-glass): renaming a
  node role drops its access until the policy is put again. Losing it loses every backup.
- Nothing secret in user data (node TLS key from SSM). Pin the AMI by ID; x86_64 Nitro
  only. Nodes use `.8`–`.15` of each subnet; new subnet users wait for `network.ready`.
- In `vault.ts`, vault-side resources take the OpenBao provider and the component as
  parent; IAM roles take `path: ROLE_PATH`, `permissionsBoundary` and the environment in
  their name. No internet/NAT gateway or `0.0.0.0/0` rule; a new AWS API gets an endpoint
  in `network.ts`. Keep `aws:PrincipalAccount` endpoint policies and the DNS firewall's
  AWS-only allowlist.
- The PrivateLink endpoint's security group is the control (the NLB skips its rules for
  PrivateLink): it admits only DSS. Match zones by ID, not name.
- The JWT signing key uses the `openbaoAccount` provider; only the DSS task role may
  `kms:Sign` (`ECDSA_SHA_256`). That role's identity half is in `infra/stacks/openbao-ci`
  (applied by hand): never write to it here.
- The KMS seal plugin is copied by digest (`image/Dockerfile`) and checked by sha256
  (`server-config.ts`): bump both; never set `plugin_auto_download`.
- No `withTelemetry` (its sidecars reach the internet). Health: legacy `uninitcode=200`;
  account vault `standbyok=true` with EC2 health, so sealed nodes leave rotation unreplaced.
- Keep `server-config.ts`'s request duration, Raft layout and audit device in step with
  Passwords' local OpenBao config. Never add the hand-made `openbao` Doppler project to
  `doppler-projects`; prod's recovery shares never go to Doppler and its root token is revoked.

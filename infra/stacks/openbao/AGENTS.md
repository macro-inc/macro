# openbao stack

## What it is

Hosted OpenBao for Passwords, dev only for now. During the move to the
`macro-openbao` account two vaults exist: the legacy Fargate task (Raft on
EFS, internal ALB in the shared VPC, still serving DSS) and its replacement,
a Raft cluster of EC2 nodes on EBS behind an NLB that DSS reaches through
PrivateLink. The replacement is prod's shape. `README.md` is the operations
guide; [the Pulumi rule](../../../.agents/rules/infra/pulumi.md) covers deploys.

## Start here

- `index.ts`: the legacy vault; creates the `AccountVault` component.
- `vault.ts`: the replacement plus its main-account pieces.
- `topology.ts`: validated stack config; `network.ts`: VPC and endpoints.
- `node-bootstrap.ts`: node user data and systemd units.
- `account.ts`: the OpenBao account provider (`openbaoAccount`).
- `server-config.ts`, `jwt-signing-key.ts`, `image/Dockerfile`.

## Checks

- From `infra/`: `bun run test:openbao` (each `*.test.ts` in its own process:
  mocks are global) and `bunx biome check stacks/openbao`.
- Previews and deploys run only from `deploy-openbao.yml`; nothing else can
  assume into the OpenBao account. The stack is not in
  `services-config.json`.

## Gotchas

- Never branch on the stack name; environment differences are `topology.ts`
  settings in `Pulumi.<stack>.yaml`.
- Legacy vault: never let two tasks open the Raft volume (keep stop-then-start
  deployment). Its ALB admits only DSS and the task's own group; never add
  CIDR ingress or interface endpoints to the shared VPC.
- Account vault nodes are rolled by hand (README "Rolling the nodes"). Never
  let Pulumi replace node instances, groups, volumes or network interfaces
  (an interface's address is the node's Raft address): don't rename groups,
  reorder `ZONES`, or move a volume's zone. Volumes are `protect` +
  `retainOnDelete`.
- Node roles are per node and attach only their own volume and interface.
  The `openbao-setup` unit runs every boot; keep it idempotent.
- The seal key policy is the key's only grant (no IAM policies); its admins
  are the deploy role and break-glass only. Renaming a node role silently
  drops its access, so put the policy again. Losing the key makes every backup
  unreadable: it stays `protect` + `retainOnDelete`.
- Nothing secret in user data; the node TLS key comes from SSM. Keep the AMI
  pinned by ID and instance types x86_64 Nitro. Node addresses use `.8`–`.15`
  of each subnet (reserved); new subnet users wait for `network.ready`.
- In `vault.ts`, vault-side resources take the OpenBao provider and the
  component as parent; IAM roles take `path: ROLE_PATH`,
  `permissionsBoundary` and the environment in the name. Never add an
  internet/NAT gateway or a `0.0.0.0/0` rule; a new AWS API gets an endpoint
  in `network.ts`. Keep `aws:PrincipalAccount` endpoint policies and the DNS
  firewall's AWS-only allowlist.
- The PrivateLink endpoint's security group is the control (the NLB skips its
  rules for PrivateLink); it admits only DSS. Zones match by ID, not name.
- The JWT signing key lives in the OpenBao account (`openbaoAccount`), never
  the default provider; only the DSS task role may `kms:Sign` with
  `ECDSA_SHA_256`. It is `protect` + `retainOnDelete`. The DSS role's
  identity half lives in `infra/stacks/openbao-ci` (applied by hand); never
  write to the DSS role here.
- The KMS seal is a plugin copied by digest in `image/Dockerfile` and checked
  by sha256 in `server-config.ts`; never enable `plugin_auto_download`. Bump
  digests and sha256 together.
- No `withTelemetry` (its sidecars reach the internet); logs go through
  `awslogs` to the `openbao` group.
- Health checks: legacy uses `uninitcode=200`; the account vault uses
  `standbyok=true` with EC2 health, so sealed nodes leave rotation unreplaced.
- Keep `server-config.ts`'s request duration, Raft layout and audit device in
  step with the Passwords local OpenBao config.
- The `openbao` Doppler project (dev only) is hand-made; never add it to
  `doppler-projects`.

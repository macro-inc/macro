# Hosted OpenBao

Passwords keeps its secret values in OpenBao; Postgres holds only metadata. The
Passwords change adds a local OpenBao to the local stack; this stack is the
hosted vault, one stack per environment (`Pulumi.dev.yaml`,
`Pulumi.prod.yaml`).

Every environment runs the **account vault** (`vault.ts`, "OpenBao account
vault"): a Raft cluster of EC2 nodes with EBS volumes, in its own VPC in
`macro-openbao` (169344408001), reached through PrivateLink. Dev and prod
differ only in stack config.

Dev also still runs the **legacy vault** (`legacy-vault.ts`, the table below,
`openbao:legacyVault: true`) in the main account's shared VPC. The first apply
of the cutover revision adopts the `openbao-dev.macro-internal.com` record and
points it at the account vault's PrivateLink endpoint. The legacy vault stays
available through its internal ALB for rollback. The account vault starts
empty ("Moving the vault to the OpenBao account").

| Piece | Choice |
| --- | --- |
| Server | Our ECR image `openbao-dev`: `quay.io/openbao/openbao:2.7.2` plus the seal plugin, both digest-pinned (`image/Dockerfile`); one Fargate task on the shared cluster |
| Storage | Integrated Raft, node `macro-dev`, on encrypted EFS through an access point (uid 100, mode 0700); IAM + TLS mount only |
| Seal | `awskms` through the external `kms-aws` plugin (2.7 dropped the built-in), baked into the image and sha256-checked before each launch; key `alias/openbao-dev`, rotation on; only the task role may use it |
| Backup | AWS Backup vault `openbao-dev`, daily at 05:00 UTC, kept 14 days |
| TLS | Internal ALB, ACM certificate for `openbao-dev.macro-internal.com`, TLS 1.2+/1.3 policy |
| Access | ALB ingress 443 only from the document storage service's security group and the OpenBao task's own (the operator tunnel); task port 8200 only from the ALB |
| Audit | Declared device `passwords`, `file_path = stdout`, `log_raw = false`; the `awslogs` driver writes it to the CloudWatch log group `openbao` (30 days), and the shared `datadog-kinesis-stream` Firehose forwards it to Datadog as `service:openbao` |
| Network | Private subnets of the shared VPC; task egress is NFS to its EFS and HTTPS to AWS APIs only in practice, but the rule is still `0.0.0.0/0` (see "Network") |
| Alarms | ECS deployment failure; no healthy target for 5 minutes |

The server's `default_max_request_duration` (90 s) matches local; the ALB idle
timeout (95 s) is longer.

## Image

`image/Dockerfile` builds on the digest-pinned upstream image and copies the
`kms-aws` binary out of its digest-pinned plugin image, so the server downloads
nothing at startup. Pulumi builds it (`linux/amd64`) and pushes it to the
`openbao-dev` ECR repository on deploy. To upgrade OpenBao or the plugin,
change both digests in the Dockerfile and `KMS_AWS_PLUGIN_SHA256` in
`server-config.ts`, from the same openbao/openbao-plugins release's
checksummed `linux_amd64` asset. A wrong checksum leaves the vault sealed, and
the deployment circuit breaker rolls back. The plugin the server used to download is still
in `plugins/` beside the Raft `data/` on EFS; nothing reads it, and it can be
deleted.

## Logs

Server and audit logs (JSON) go to the CloudWatch log group `openbao`, and the
shared Firehose forwards them to Datadog. Datadog's Firehose docs name a
non-Lambda log group's source and service after the group, so they arrive as
`service:openbao`; no other non-Lambda group uses this stream yet, so after the
first deploy confirm with `@aws.awslogs.logGroup:openbao`. The Firehose adds no
`env` tag. The task runs no Datadog agent or Grafana Alloy sidecar:
there is no live container CPU/memory view in Datadog (CloudWatch ECS metrics
remain, and the alarms below use CloudWatch), no copy of the logs in dev
Grafana, and no traces (OpenBao never sent any). OpenBao telemetry was never
configured.

## Network

The task runs in the shared VPC's private subnets, whose route tables send
`0.0.0.0/0` to a NAT, and that VPC has no AWS interface endpoints. At runtime
the task reaches only AWS APIs: ECR and S3 for the image pull, CloudWatch Logs,
KMS for the seal, and `ssmmessages` for ECS Exec. The HTTPS egress rule is still
`0.0.0.0/0`, because private-DNS interface endpoints in the shared VPC would
reroute every dev and prod service there. Moving OpenBao into its own VPC with
no NAT or internet gateway removes that rule.

## OpenBao account vault

One code path for every environment: `vault.ts` reads its shape from stack
config (`topology.ts`), and nothing branches on the stack name.

| Setting | Meaning | dev | prod |
| --- | --- | --- | --- |
| `openbao:deployRoleArn` | The bootstrap's deploy role, named as administrator in the key policies | `openbao-deploy-dev` | `openbao-deploy-prod` |
| `openbao:hostname` | The name DSS calls; the ACM certificate covers it | `openbao-dev.macro-internal.com` | `openbao.macro-internal.com` |
| `openbao:nodeCount` | Raft voters, one instance and volume each: 1, 3 or 5 | 3 | 3 |
| `openbao:instanceType` | An x86_64 Nitro family from the allowlist in `topology.ts` (the image is `linux/amd64`; volumes are found as NVMe) | `t3.small` | `m6i.large` |
| `openbao:vpcCidr` | A `10.x.0.0/16`, one `/24` per zone; never shared between environments | `10.89.0.0/16` | `10.90.0.0/16` |
| `openbao:replicaRegion` | The disaster-recovery region: the seal and snapshot keys are multi-Region keys with a replica there, and snapshots replicate to a bucket there. Fixed at the first deploy | `us-west-2` | `us-west-2` |
| `openbao:snapshotRetentionDays` | How long Object Lock keeps each Raft snapshot, 1 to 365 | 7 | 30 |
| `openbao:legacyVault` | Whether the main-account legacy vault still runs (without the hostname, which the account vault always serves) | `true` | `false` |

| Piece | Choice |
| --- | --- |
| Account | `macro-openbao`. Deploys run only from `deploy-openbao.yml`, which holds two GitHub OIDC sessions and writes them as AWS profiles. `main` is a main-account role for the main-account side; `openbao` is the OpenBao account's own deploy role for `up`, or its read-only preview role for a preview. The provider in `account.ts` uses `openbao` and tags everything `openbao:env=<stack>`. No main-account principal can assume into this account. Roles live under `/openbao/<stack>/` with the `openbao-boundary-<stack>` permissions boundary, as the account bootstrap requires |
| Nodes | `nodeCount` one-instance Auto Scaling groups `openbao-<stack>-<n>`, node `n` in zone `n mod 3`, so three nodes span three zones. Each instance runs Amazon Linux 2023 from a pinned AMI (`AMI_ID` in `vault.ts`), IMDSv2 only, with an encrypted root volume and its node's own role (`openbao-node-role-<stack>-<n>`). A launch hook keeps a new instance out of service until its OpenBao answers; one that doesn't within 20 minutes is abandoned and replaced. Groups also replace an instance that fails EC2 status checks, never one that is only sealed |
| Storage | Integrated Raft, node ID `openbao-<stack>-<n>`, on that node's own encrypted gp3 EBS volume (20 GiB). Each node also has a network interface with a fixed address (`10.x.<zone>.<10 + n>`, inside an explicit subnet reservation of `.8`–`.15` so AWS never assigns it elsewhere), which it advertises to Raft. Both are `protect` + `retainOnDelete` and outlive instances: a replacement attaches them on boot and comes back with the same Raft identity and address (Raft knows peers by address). Only the node's own role may attach them, and only to an instance tagged as that node |
| Server | Docker runs our ECR image `openbao-<stack>` by digest (the same `image/Dockerfile` as the legacy vault) with host networking under the systemd unit `openbao`. Before it, on every boot, the oneshot `openbao-setup` attaches the interface and volume, mounts and grows the volume, refreshes the TLS key, and installs Docker from the Amazon Linux repository if missing, at the version the pinned AMI's release locks. The repository is not force-deleted |
| Joining | `retry_join` with `auto_join` over the EC2 API: every node looks for instances tagged `openbao-cluster=openbao-<stack>` and joins the leader over verified TLS |
| Seal | `awskms` through the `kms-aws` plugin baked into the image, sha256-checked before each launch; key `alias/openbao-<stack>`, rotation on, `protect` + `retainOnDelete`. Only the node roles may use it. Only the deploy role and the break-glass permission set may administer it, with no grants. It is a multi-Region key with a replica (same alias, same policy) in `replicaRegion`, so a vault restored in that region unseals with the same key material |
| TLS | End to end. DSS reaches the NLB's TLS listener (ACM certificate for `hostname`, TLS 1.2+/1.3 policy); the NLB reaches each node over TLS (HTTPS health checks); nodes verify each other when joining. The nodes share one certificate for `node.openbao.internal`, valid 3 years, from a private CA that exists only in Pulumi state (both CA resources are protected); its key reaches nodes through the SSM SecureString `/openbao/<stack>/node-tls-key`, never user data. Raft on port 8201 adds OpenBao's own mutual TLS |
| Health | NLB target health is `/v1/sys/health` (active-only): only the active leader answers 200 and stays in rotation; standbys (429), sealed (503), uninitialized and unjoined nodes (501) stay out. Cluster server config also sets `disable_standby_reads = true` |
| PrivateLink | The NLB is a VPC endpoint service only the main account may connect to, with acceptance required. The one accepted endpoint is in the shared VPC (zones a, b and c), and its security group admits only the document storage service |
| Network | VPC from `vpcCidr` (`network.ts`), one private subnet per zone in `ZONES`, placed by zone ID (`use1-az6`, `use1-az1`, `use1-az2`) so they match DSS's subnets across accounts. No internet or NAT gateway; the account's SCPs deny both. Private-DNS endpoints for `ecr.api`, `ecr.dkr`, `logs`, `kms`, `ec2`, `ssm`, `ssmmessages`, `ec2messages` and `autoscaling`, which admit only this account's principals (KMS and Logs also only its resources), and an S3 gateway endpoint that only reads ECR's layer bucket and the Amazon Linux repository. A Route 53 Resolver DNS Firewall answers only `amazonaws.com` names and the instances' own `ec2.internal` hostnames |
| Egress | Nodes reach only their peers (8200, 8201), those endpoints, the S3 prefix list and their own NLB; no `0.0.0.0/0` |
| Access | AWS Systems Manager Session Manager; no SSH key, no port 22 |
| Backup | Hourly Raft snapshots to S3, the primary backup ("Raft snapshots"). AWS Backup vault `openbao-<stack>` (`protect` + `retainOnDelete`): daily EBS snapshots of every node's volume at 05:00 UTC, kept 14 days |
| DNS | An alias record for `hostname` in the main account's `macro-internal.com` zone, pointing at the PrivateLink endpoint |
| Logs | Docker's `awslogs` driver writes server and audit logs (one stream per node) to the log group `openbao-<stack>` (30 days), which subscribes to a CloudWatch Logs destination in the main account that writes into the same Datadog Firehose. Datadog names it `service:openbao-<stack>` |
| Alarms | Fewer than 1 healthy NLB target (no active leader) for 5 minutes, and any node group without an instance in service. EventBridge adds: `CreateGrant`, `PutKeyPolicy`, `ScheduleKeyDeletion`, `DisableKey` or `DisableKeyRotation` on the seal key (CloudTrail management events), and backup jobs that fail, abort or expire. All go to the SNS topic `openbao-alarms-<stack>` in this account. CloudWatch can't notify a topic in another account, and nothing subscribes to this one yet. Before init every node is unhealthy, so the first alarm is expected |

Take operator values from `pulumi stack output account --json`: `nodes`
(each node's ID, zone, volume and group), `loadBalancerDnsName` and
`nodeCaCertificatePem`.

### Image choice

Nodes keep ECR and Docker instead of installing the OpenBao binary on the host:
the image is already pinned by digest, the seal plugin inside it is checked by
sha256 on every launch, and the legacy vault runs the very same build. Docker's
`awslogs` driver ships the logs without a CloudWatch agent, and nothing is
fetched at runtime except through the ECR and S3 endpoints.

### Account bootstrap needs

Before the first `pulumi up`, the account bootstrap must give the deploy role
and the operators what this shape uses:

- **Deploy role:** on top of what the stack already creates:
  - EC2 launch templates, instances, EBS volumes, network interfaces with a
    chosen private address, and subnet CIDR reservations.
  - Auto Scaling groups with lifecycle hooks (`autoscaling:PutLifecycleHook`),
    and the Auto Scaling service-linked role.
  - Instance profiles, with `iam:PassRole` on `/openbao/<stack>/*`.
  - SSM parameters under `/openbao/<stack>/`.
  - EventBridge rules and targets (`events:PutRule`, `PutTargets`,
    `DeleteRule`, `RemoveTargets`, `Describe*`, `List*`, `TagResource`).
  - SNS topic policies (`sns:SetTopicAttributes`).
  - Administering the seal key: its policy admits only the role named in
    `openbao:deployRoleArn` and `AWSReservedSSO_OpenBaoBreakGlass_*`, so the
    bootstrap's role names must match.
- **Permissions boundary:** must allow what the node roles grant:
  - the Session Manager actions;
  - `ec2:DescribeInstances`, `ec2:AttachVolume` and
    `ec2:AttachNetworkInterface`;
  - `autoscaling:CompleteLifecycleAction`;
  - `ssm:GetParameter`, with `kms:Decrypt` through SSM and `kms:CreateGrant`
    through EC2;
  - the ECR pull and CloudWatch Logs writes;
  - the seal key's KMS actions.
- **Raft snapshots** (`snapshots.ts`), which the bootstrap sheet predates:
  - Deploy role: `s3:*` on `arn:aws:s3:::openbao-<stack>-raft-snapshots-*`
    and its objects, and `iam:PassRole` of `/openbao/<stack>/*` to
    `s3.amazonaws.com` (the replication role). The other environment's deny
    gains the same bucket pattern.
  - Boundary: `s3:PutObject` and `s3:AbortMultipartUpload` for the node
    roles; for the replication role `s3:GetReplicationConfiguration`,
    `s3:ListBucket`, `s3:GetObjectVersionForReplication`,
    `s3:GetObjectVersionAcl`, `s3:GetObjectVersionTagging`,
    `s3:GetObjectRetention`, `s3:GetObjectLegalHold`, `s3:ReplicateObject`
    and `s3:ReplicateTags`. Its KMS statement already covers the keys.
  - The multi-Region keys: `kms:ReplicateKey` (in the deploy role already)
    and `kms:CreateKey` in `replicaRegion`, which the SCPs must allow.
- **CloudTrail:** a trail (the org trail) recording this account's
  management events, without excluding KMS, so EventBridge sees the seal key's
  API calls.
- **Operators (`OpenBaoOperator`):** `ssm:StartSession` on instances tagged
  `openbao-cluster=openbao-<stack>` (with the port-forwarding documents), and
  `autoscaling:Describe*`. Rolling a node also needs
  `autoscaling:TerminateInstanceInAutoScalingGroup` on the node groups. The
  previous ECS Exec grants on the `openbao-dev` cluster can go.

### Reaching a node

```sh
instance=$(aws autoscaling describe-auto-scaling-groups \
  --auto-scaling-group-names openbao-dev-0 \
  --query 'AutoScalingGroups[0].Instances[0].InstanceId' --output text)
aws ssm start-session --target "$instance"     # a shell; then:
sudo docker exec openbao bao status             # BAO_ADDR and the CA are set
```

The operator tunnel to the verified HTTPS origin works as for the legacy vault
("Operator tunnel"), through a node instead of the task: target
`$instance`, host `loadBalancerDnsName`, and local port 28443 so both tunnels
can be open at once.

### Initializing the account vault

Once, on any one node: forward its port 8200 and run the init from
"First deploy and init" step 4 against it. The node's certificate is for
`node.openbao.internal`, so pass that name and the CA:

```sh
pulumi stack output account --json | jq -r .nodeCaCertificatePem > /tmp/openbao-ca.pem
aws ssm start-session --target "$instance" \
  --document-name AWS-StartPortForwardingSession \
  --parameters '{"portNumber":["8200"],"localPortNumber":["28200"]}'
# in another shell, the step 4 commands with:
bao operator init -address=https://127.0.0.1:28200 \
  -ca-cert=/tmp/openbao-ca.pem -tls-server-name=node.openbao.internal \
  -recovery-shares=1 -recovery-threshold=1 -format=json > "$init"
```

The other nodes join within a minute. `bao operator raft list-peers` (with the
root token) shows every node as a voter.

### Rolling the nodes

Pulumi never replaces a running node: a new AMI, instance type, certificate or
server config only creates a new launch template version. Apply it one node at
a time (explicit permission each time):

1. Check `bao operator raft autopilot state`: `healthy`, and
   `failure_tolerance` at least 1 (with one node, rolling is an outage of a
   few minutes).
2. Pick a standby. Terminate its instance without lowering the group's size:

   ```sh
   aws autoscaling terminate-instance-in-auto-scaling-group \
     --instance-id <id> --no-should-decrement-desired-capacity
   ```

   The group launches a replacement from the latest template; it waits for the
   node's volume and interface, attaches both and rejoins. It stays out of
   service until its OpenBao answers (the launch hook).
3. Wait for autopilot to report `healthy` again, then the next standby.
4. `bao operator step-down` on the leader, and roll it last.

Never rename a node group or change `ZONES` order: either moves a protected
volume and blocks the deploy, and a replaced node interface changes the node's
Raft address.

### Account vault backups and restore

EBS snapshots are crash-consistent and Raft's store is crash-safe, so any one
node's snapshot holds the whole vault as of its last commit. To restore after
losing data (explicit permission; the seal key must still exist):

1. Set every node group to 0 (`aws autoscaling update-auto-scaling-group
   --auto-scaling-group-name <group> --min-size 0 --desired-capacity 0`).
2. Restore one node's recovery point to a new volume in that node's zone, and
   with a temporary helper instance (or by hand in a session) copy its
   contents over that node's volume.
3. On that node, before starting it, write
   `/var/lib/openbao/data/raft/peers.json` naming only itself, so it comes back
   as a one-node cluster. Wipe the other nodes' volumes (`data/`).
4. Scale the groups back to 1, that node first. The others join it as new
   peers.

Raft snapshots are the primary backup; restore from one first.

### Raft snapshots

`openbao-snapshot.timer` runs hourly (within 5 minutes after the hour) on
every node. The active node logs in with its TLS certificate through the
`cert` auth method, saves `bao operator raft snapshot save`, uploads it to
`openbao-<stack>-raft-snapshots-169344408001-<region>` under
`raft/<yyyy>/<mm>/<dd>/<hhmmss>Z-<node>.snap` with a SHA-256 checksum, revokes
its token, and logs `openbao raft snapshot saved` to its log group, which the
Datadog snapshot age monitor counts. Standbys skip.

| Piece | Choice |
| --- | --- |
| Bucket | Private (owner-enforced, public access blocked), versioned, TLS-only, SSE-KMS with its own key `alias/openbao-<stack>-snapshots` (bucket key on, rotation on). Bucket and key are `protect` + `retainOnDelete` |
| Lock | Object Lock in governance mode for `snapshotRetentionDays`, the default on every object. The bucket policy denies `s3:BypassGovernanceRetention`, `s3:DeleteObjectVersion`, `s3:PutObjectRetention` and `s3:PutObjectLegalHold` to everyone but break-glass. Governance, not compliance, so break-glass can still remove a snapshot early (a purge that must reach backups, a snapshot written by mistake); under compliance even that waits out the retention |
| Expiry | Lifecycle expires a snapshot the day after its lock ends, removes noncurrent versions a day later, and aborts unfinished uploads after a day |
| Writers | Only the node roles, only `s3:PutObject` and `s3:AbortMultipartUpload` under `raft/`; the S3 gateway endpoint admits those writes to this bucket only, as this account. No node can list, read or delete a snapshot |
| Replica | S3 replication copies every new snapshot to the same-named bucket in that region (same lock, lifecycle and policy), encrypted with the snapshot key's replica there, by its own role `openbao-<stack>-snapshot-replication`. Deletions are not replicated |
| Readers | Break-glass, through S3 (`kms:Decrypt` via S3 on the snapshot key) |

Enable the snapshot login once, right after init, with the root token:

```sh
bao auth enable cert
echo 'path "sys/storage/raft/snapshot" { capabilities = ["read"] }' |
  bao policy write raft-snapshot -
bao write auth/cert/certs/raft-snapshot certificate=@/tmp/openbao-ca.pem \
  allowed_common_names=node.openbao.internal token_policies=raft-snapshot \
  token_ttl=5m token_max_ttl=15m
```

Any node's certificate logs in, and the token can only read a snapshot,
whose contents stay encrypted by the vault's barrier.

**Restore** (explicit permission; the seal key, or its replica, must exist):
as break-glass, download the newest good snapshot. Bring up a vault: this
stack's nodes after wiping their volumes, or a scratch stack in
`replicaRegion` whose seal is the replica key. The replica keys' policies
name only this stack's node roles, so for a scratch stack break-glass first
adds its node roles to the seal key replica's `AllowOpenBaoSeal` statement.
Initialize it, then run
`bao operator raft snapshot restore -force <file>` with that vault's root
token. The restored vault unseals with the original seal key and has the
original data, root token state and recovery keys.

### Node certificate expiry

The node certificate is valid 3 years. Pulumi issues a new one on the first
deploy in its last 30 days; roll every node after that deploy. Nothing alarms
on expiry yet ("Still to build"). The snapshot login trusts the CA, so a
reissued certificate keeps working.

## Moving the vault to the OpenBao account (once)

Raft data can't move accounts: the legacy EFS volume stays in its account, and
the seal key wrapping the vault's root key is the main account's. OpenBao can't
migrate from one AWS KMS seal to another. Dev Passwords data is disposable, so
the replacement starts empty and nothing is copied: every dev team's items and
TOTP enrollments are lost at the switch. Every step needs explicit permission.

1. **Prepare on the pre-cutover revision.** Use the account vault deployed by
   the revision that kept `openbao-dns` on the legacy ALB. If it still needs
   deployment, deploy that revision before merging the cutover, while it is on
   `main`. The first apply of the cutover revision changes live DNS. Complete
   the initialization, provisioning and smoke tests below before that apply.
2. **Initialize** the replacement once, on any one node ("Initializing the
   account vault"). Store the new values in Doppler `openbao/dev` as
   `OPENBAO_ACCOUNT_ROOT_TOKEN` and `OPENBAO_ACCOUNT_RECOVERY_KEY`, next to the
   legacy ones. Verify that Raft is initialized and unsealed, the expected
   nodes have joined, the PrivateLink endpoint is accepted and `available`,
   and the NLB targets are healthy. Through the account operator tunnel on
   port 28443, verify TLS for the original hostname and confirm that the
   `passwords` audit device is enabled with `log_raw = false`.
3. **Provision** the replacement using its own `OPENBAO_ACCOUNT_ROOT_TOKEN`
   as `BAO_TOKEN` and the account tunnel at `127.0.0.1:28443`. Use the public
   key, issuer and algorithm of the **currently running DSS signer** for team,
   lifecycle and provisioner JWT auth. Confirm which signer the running tasks
   use before selecting the key. Follow the [provisioning procedure](../../openbao/README.md)
   and pass `--provisioner-public-key`, `--provisioner-issuer` and
   `--provisioner-alg` on the first run. Set `--jwt-alg` and `--provisioner-alg`
   to match the running signer (ES256 for KMS, RS256 for RSA).
   From the DSS network, smoke-test fresh authenticated operations
   against `consumerEndpointDnsName` while preserving the original hostname
   for TLS and HTTP, for example with `curl --connect-to` and the endpoint
   DNS name as the destination. Verify team access, lifecycle login and scoped
   provisioning before changing DNS.
4. **Switch traffic by applying this revision** (`deploy-openbao`, env `dev`,
   action `up` from `main`). Review the dev preview for the exact revision
   before approving the apply. It must show the account vault adopting the
   existing `openbao-dns` record and updating its alias target to
   `consumerEndpointDnsName` in place, with no DNS create, delete or replace
   and no unexpected legacy resource changes. After the apply, check from the
   DSS network that the hostname resolves to the replacement and repeat the
   authenticated smoke tests on fresh connections through the normal hostname.
5. **Retire the legacy vault** in a follow-up change after verification is
   complete and the rollback window closes. Set `openbao:legacyVault: false`
   in `Pulumi.dev.yaml`, then delete `legacy-vault.ts` and the setting. Its
   seal key, EFS volume and backup vault are `protect` + `retainOnDelete`.
   Unprotect them in state first, and delete them by hand only when asked.

### DNS rollback

Keep the legacy service, ALB and storage running through verification. To
roll back traffic, keep the adopted record under the account vault component
and change its alias target and target zone ID to the retained legacy ALB's
DNS name and hosted zone ID. Preview the rollback revision and require a
single in-place DNS retarget with no DNS create, delete or replace before
applying it. The pre-cutover program lacks a reverse Pulumi alias and cannot
safely adopt the record back. Allow for cached DNS answers and existing
connections to the replacement. Verify DNS and fresh authenticated requests
to the legacy vault from the DSS network.

DNS rollback restores routing only. Each vault has its own Raft data and
service tokens. Writes made after cutover stay on the replacement, and DSS
must obtain fresh tokens from the legacy vault after rollback.

## First deploy and init (once)

1. Deploy the stack (explicit permission required). The task becomes healthy
   while uninitialized.
2. Create the Doppler project `openbao` with a `dev` config only.
3. Forward the task's API port over SSM (ECS Exec is enabled):

   ```sh
   cluster=<cloudStorageClusterName output of the document-storage dev stack>
   task=$(aws ecs list-tasks --cluster "$cluster" --service-name openbao \
     --query 'taskArns[0]' --output text)
   runtime=$(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" \
     --query "tasks[0].containers[?name=='openbao'].runtimeId | [0]" --output text)
   aws ssm start-session --target "ecs:${cluster}_${task##*/}_${runtime}" \
     --document-name AWS-StartPortForwardingSession \
     --parameters '{"portNumber":["8200"],"localPortNumber":["18200"]}'
   ```

4. In a second shell, initialize with a local `bao` CLI
   (`nix shell nixpkgs#openbao`). The output goes to a private file, never to
   the terminal, and that file is kept until Doppler holds both values. Init
   runs only once, so if any later step fails, keep the file and retry from the
   upload:

   ```sh
   umask 077
   init=$(mktemp)
   bao operator init -address=http://127.0.0.1:18200 \
     -recovery-shares=1 -recovery-threshold=1 -format=json > "$init"
   jq '{OPENBAO_ROOT_TOKEN: .root_token, OPENBAO_RECOVERY_KEY: .recovery_keys_b64[0]}' "$init" \
     | doppler secrets upload -p openbao -c dev /dev/stdin > /dev/null
   cmp -s <(jq -r .root_token "$init") \
          <(doppler secrets get OPENBAO_ROOT_TOKEN -p openbao -c dev --plain) &&
   cmp -s <(jq -r '.recovery_keys_b64[0]' "$init") \
          <(doppler secrets get OPENBAO_RECOVERY_KEY -p openbao -c dev --plain) &&
   shred -u "$init"
   ```

   If `$init` still exists afterwards, the upload or the check failed. Rerun
   the upload and the checks; never rerun `operator init`. With KMS auto-unseal
   the vault unseals itself on every restart. The recovery key is only for
   `bao operator generate-root`.

## Operator tunnel

Operators reach the legacy vault's verified HTTPS origin through an SSM
port-forward that runs inside the OpenBao task and connects to the retained
ALB's DNS name. The ALB admits the task's security group for this connection.
TLS is still checked against
`openbao-dev.macro-internal.com`, so the client knows it is talking to this
vault:

```sh
target=<ecs:<cluster>_<task id>_<openbao container runtime id>, as in step 3 above>
legacy_alb_dns_name=<DNS name of the retained internal ALB>
aws ssm start-session --target "$target" \
  --document-name AWS-StartPortForwardingSessionToRemoteHost \
  --parameters "host=$legacy_alb_dns_name,portNumber=443,localPortNumber=18443"
# in another shell:
curl --connect-to openbao-dev.macro-internal.com:443:127.0.0.1:18443 \
  https://openbao-dev.macro-internal.com/v1/sys/health
```

Only the TCP endpoint moves to the local port. The origin stays exactly
`https://openbao-dev.macro-internal.com`, with no port, in both the Host header
and the TLS name, so you don't need to bind local port 443. Hosted provisioning
connects the same way, through `--connect 127.0.0.1:18443` for the legacy vault
or `--connect 127.0.0.1:28443` for the account vault. Use the target vault's
tunnel and credentials for provisioning and any other administration. The plain
port-forward to 8200 in step 3 is only for the one-time init.

## Provisioning

For routine dev provisioning after cutover, open the [account vault
tunnel](#reaching-a-node) on `127.0.0.1:28443` and pass
`OPENBAO_ACCOUNT_ROOT_TOKEN` from Doppler `openbao/dev` as `BAO_TOKEN`.
Port `18443` and `OPENBAO_ROOT_TOKEN` are legacy-only.

`infra/openbao/provision.py` provisions a team's namespace, mounts, policies,
and JWT roles through the operator tunnel, with the same logic as the local
bootstrap; [its README](../../openbao/README.md) has the procedure. Only
explicitly provisioned teams work, because creating a team does not create its
namespace: each new team needs its own run. Its JWT roles allow no clock
leeway, so DSS and the vault must keep synchronized clocks (Fargate and the
account vault's Amazon Linux nodes both use Amazon Time Sync).

The document storage service's dev Doppler config holds `OPENBAO_ADDRESS`,
`PASSWORDS_JWT_ISSUER`, and `PASSWORDS_JWT_KMS_KEY_ID` together; it refuses a
partial set.

## JWT signing key

The document storage service signs its ES256 login JWTs, the scoped
provisioner's included, with the asymmetric KMS key
`alias/passwords-jwt-dev` (`ECC_NIST_P256`, `SIGN_VERIFY`;
`jwt-signing-key.ts`, output `passwordsJwtKmsKeyArn`). It lives in the
dedicated OpenBao AWS account (`macro-openbao`, 169344408001), which holds dev
and prod as separate stacks; this stack reaches it through the `openbao`
profile that `deploy-openbao.yml` writes (`account.ts`). The deploy and preview
roles there trust GitHub's OIDC provider in that account, and come from the
account bootstrap; they must exist before the first run.

The private half never leaves KMS. The key policy gives the OpenBao account's
root administration only: no `kms:Sign` and no `kms:CreateGrant`. Only the
document storage task role in the main account may sign, and only with `ECDSA_SHA_256`; it may also
read the public key. Cross-account use also needs the matching IAM statement on
that role. That statement is a static inline policy, `openbao-passwords-jwt-sign`,
applied by hand from `infra/stacks/openbao-ci` (scoped by the key's alias). This
stack writes nothing to the role, so the CI roles that deploy it can't change
what the document storage service may do. DSS names the key by ARN
(`PASSWORDS_JWT_KMS_KEY_ID`), because aliases don't resolve across accounts.
Each JWT mount, the provisioner's included, trusts the key's public half, the
stack output `passwordsJwtPublicKeyPem`. Pulumi reads it through the deploy role, because the
operators' view-only access lacks `kms:GetPublicKey`. The key is `protect` +
`retainOnDelete`: replacing it changes the key every namespace trusts. A main-account administrator can
still assume or change the DSS role, so CloudTrail `Sign` events in the OpenBao
account are the record of who signed.

## Backups

The legacy vault's; the account vault's are in "Account vault backups and
restore".

The daily AWS Backup job copies files while OpenBao may be writing Raft data, so
a recovery point can be inconsistent. That is acceptable for dev. Before a backup
you depend on (an upgrade, a risky change), stop the task first, then scale back
up:

```sh
aws ecs update-service --cluster "$cluster" --service openbao --desired-count 0
aws backup start-backup-job --backup-vault-name openbao-dev \
  --resource-arn "$(pulumi stack output fileSystemArn --stack macro-inc/dev)" \
  --iam-role-arn "$(pulumi stack output backupRoleArn --stack macro-inc/dev)"
# wait for the job to finish (aws backup describe-backup-job), then:
aws ecs update-service --cluster "$cluster" --service openbao --desired-count 1
```

## Restore

The legacy vault's, from its EFS backups.

1. Scale the service to 0 (see above).
2. In AWS Backup, restore the recovery point to **this** file system with an
   item-level restore of `/openbao` (or the current `dataDirectory`). AWS Backup
   writes it under a new top-level directory, `/aws-backup-restore_<timestamp>/`,
   and keeps ownership (uid 100).
3. Point the stack at the restored copy and redeploy. Access points are
   immutable, so this replaces the access point:

   ```sh
   pulumi config set dataDirectory /aws-backup-restore_<timestamp>/openbao --stack macro-inc/openbao/dev
   ```

4. Commit the `Pulumi.dev.yaml` change, merge it, and deploy it with `deploy-openbao` (env `dev`, action `up`; explicit permission required). The seal key must still exist. The old
   directory stays on the file system until you delete it.

## Prod

Prod is `Pulumi.prod.yaml`: the account vault with three `m6i.large` nodes,
one per zone, `10.90.0.0/16`, `openbao.macro-internal.com`, `us-west-2` as the
replica region and 30 days of snapshots. It has no legacy vault. Its data
starts in this account and is never migrated, because a vault's data can't
move between accounts or seal keys. In order, each with its own go:

1. The account bootstrap, with the prod deploy role and boundary and the
   snapshot additions ("Account bootstrap needs").
2. `deploy-openbao`, env `prod`, action `preview`; then action `up`, which the
   `openbao-prod` environment's reviewers approve. No preview can run before
   step 1: the preview roles don't exist yet.
3. Init once with five PGP-encrypted recovery shares, three to recover
   (`-recovery-shares=5 -recovery-threshold=3 -recovery-pgp-keys=...`, never
   into Doppler), enable the snapshot login ("Raft snapshots"), provision,
   and revoke the root token.
4. Once the first snapshot is in the bucket, apply the monitoring stack
   (`monitors/openbao.ts`; its snapshot age monitor alerts on silence).

### Monitoring

`infra/stacks/monitoring/monitors/openbao.ts` declares, per environment, the
monitors whose data reaches Datadog today: leader churn, Raft quorum loss or
failed pre-vote elections, and snapshot age over two hours (this stack's logs),
and KMS refusing DSS's `Sign` (DSS's logs). Seal
state, autopilot health and failure tolerance, Raft commit latency and audit
failures need OpenBao's telemetry (`vault.core.unsealed`, `vault.autopilot.*`,
`vault.raft.commitTime`, `vault.audit.*`), which nothing ships: the nodes run
no Datadog agent and have no route to Datadog. Those monitors come with that
metrics path. Meanwhile the in-account CloudWatch alarms ("Alarms" above)
cover node health and sealed nodes (unhealthy NLB targets), but they notify
only an SNS topic nobody subscribes to.

### Still to build

- **Telemetry:** a metrics path from the nodes to Datadog (a Datadog agent
  over Datadog's PrivateLink endpoints, or the CloudWatch agent with a Datadog
  integration for this account), the server's `telemetry` stanza, and with
  them the seal, autopilot, Raft commit and audit failure monitors.
- **Alarm delivery:** subscribe `openbao-alarms-<stack>` to on-call.
- **Node certificate expiry** alert.
- **Credentials and provisioning:** a scoped provisioner identity and
  automatic namespace provisioning on team creation (the provisioner
  service); `infra/openbao/provision.py` still targets dev's hostname only.
- **Key rotation:** roles that trust the old and new signing keys together
  (`jwt_validation_pubkeys` takes a list), so rotation needs no outage.
- **Account:** CloudTrail alarms on `Sign` volume and on any other caller of
  the JWT signing key.
- **Service URL:** `OPENBAO_ADDRESS` becomes a typed `service_urls` entry.
- **Audit retention:** audit logs kept in immutable storage beyond the log
  group's 30 days.
- **DR drill:** restore a snapshot into a scratch stack in the replica region
  and read a canary item.

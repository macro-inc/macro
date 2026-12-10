# Observability cluster: AWS layer

The AWS resources for the observability EKS cluster in Ohio (us-east-2), in
OpenTofu written in Nix with [terranix](https://terranix.org). It is the first
of the two layers that move Grafana, Loki, Tempo, Mimir and Alloy ingest off
the single NixOS host in [`infra/stacks/observability`](../../../stacks/observability/README.md);
what runs inside the cluster is `../cluster` (nixidy, applied by Argo CD).

Nothing here is applied by CI. Every `tofu apply` is run by hand, after
approval, with the steps under [First apply](#first-apply).

## What it creates

| File | Resources |
| --- | --- |
| `bootstrap/state.nix` | The state bucket `macro-observability-k8s-tofu-state`: versioned, encrypted, private, TLS only. Holds the state of both configs. |
| `modules/network.nix` | Private subnets in us-east-2b (`10.88.16.0/20`) and 2c (`10.88.32.0/20`), on the stack's private route table (its single NAT and S3 gateway endpoint). |
| `modules/eks.nix` | EKS cluster `observability` (API access entries only, public endpoint limited to given CIDRs, control-plane logs 30 days, standard support only), managed node groups (`settings.cluster.nodeGroups`) on AL2023 across 2a/2b/2c: `observability-xlarge`, 6 × m7g.xlarge, two per zone, and `ci`, 1 to 8 × m7a.2xlarge (amd64, 200 GiB disk for the runners' node caches) for Forgejo's runners, labelled `macro.com/pool=ci` and tainted `ci=true:NoSchedule`, on its own node role without SSM whose network-interface permissions are limited to this VPC and whose image pulls to the EKS add-on registry (a CI job can become root on its node through the runners' privileged Docker, `../cluster/README.md` "Forgejo runners"), sized by the cluster-autoscaler (its Auto Scaling group carries the discovery and node-template tags; apply ignores its desired size), add-ons VPC CNI (network policy on), kube-proxy, Pod Identity agent, CoreDNS, EBS CSI, and one cluster-admin access entry, for the role `observability-eks-admin` ("Cluster access"). |
| `modules/pod-identity.nix` | One role per service account (below), bound with Pod Identity. |
| `modules/buckets.nix` | Buckets `macro-observability-k8s-{loki,tempo,mimir}`, configured as the host's buckets. Loki and Tempo use theirs while the cluster is tested and move to the host's at the switch; Mimir keeps its own. Forgejo's `macro-forgejo`, the same plus versioning, noncurrent versions kept 30 days. |
| `modules/rds.nix` | Grafana's Postgres 17, db.t4g.small, Multi-AZ, 20 GiB gp3, reachable only from the cluster security group; its RDS-managed password rotates once a year (first Sunday of January, 05:00–06:00 UTC) instead of every 7 days. |
| `modules/forgejo.nix` | Forgejo's Postgres 17 `observability-forgejo` (db.t4g.micro, single-AZ, 20 GiB gp3, TLS only by parameter group, 14-day backups, RDS-managed password rotated yearly like Grafana's), reachable only from the cluster security group; its secrets under `forgejo/`, created without a value ("Forgejo"); and an AWS Backup vault and plan (daily, kept 35 days) for every EBS volume tagged `kubernetes.io/created-for/pvc/namespace = forgejo` (the EBS CSI driver tags each volume it provisions), with its backup role. |
| `modules/forgejo-ssh.nix` | Git over SSH (`settings.forgejo.ssh`): an internet-facing Network Load Balancer `obs-k8s-forgejo-ssh` in the ALB's public subnets, TCP 22 open only to `sourceCidrs` (the agent host, `agentHostCidr`; people use HTTPS), forwarding to the IP target group `obs-k8s-forgejo-ssh` (Forgejo's SSH port 2222, TCP health check), its security group rules NLB → pods, the record `ssh.git.macro-internal.com` (an alias for the NLB, or once `tailnetAddress` is set an A record for Forgejo's SSH node in the tailnet, "Tailnet"), and once `forgejo.serving` a no-healthy-target alarm. |
| `modules/forgejo-image.nix` | Macro's Forgejo image (`settings.forgejo.image`): ECR repository `forgejo` (immutable tags, scan on push; keeps the newest 30 multi-arch images, `<tag>`, for rollback and their platform images, `<tag>-amd64`/`-arm64`, 10 releases longer; untagged leftovers expire after 14 days), which the nodes pull with their ECR read policy, and the role `forgejo-image-push`, which only GitHub Actions in `macro-inc/forgejo` on `macro` or a `v*-macro.*` tag can assume (through the account's GitHub OIDC provider, read as a data source) and which may push only to that repository. The fork's `MACRO.md` has the build and rollback. |
| `modules/tailnet.nix` | The secret `observability/k8s/tailscale-operator` (`settings.tailnet.operatorSecret`), without a value: the Tailscale operator's OAuth client ("Tailnet"). |
| `modules/edge.nix` | IP target groups `obs-k8s-grafana`, `obs-k8s-otlp` and `obs-k8s-argocd` and the security group rules ALB → pods on port 8080; `obs-k8s-forgejo` (port 3000, `GET /api/healthz`) straight to the Forgejo pods, with its own rules on 3000. At the switch (`settings.switched`), listener rules for `grafana.`, `otlp.`, `argo.` and `git.macro-internal.com` (priorities 10 to 13). `argo.` and `git.` are new, not the stack's (`own`), so this layer also makes their alias records (A only: the ALB is IPv4) and DNS-validated certificates added to the stack's listener by SNI. |
| `modules/lb-logs.nix` | Load balancer logs (`settings.lbLogs`): the private bucket `macro-observability-k8s-lb-logs` (SSE-S3, TLS only, no public access, objects expire after 90 days; its policy admits ALB access logs under `alb/` and VPC flow log delivery) and VPC flow logs of the SSH NLB's two network interfaces into `forgejo-ssh/` (a TCP-only NLB gets no access logs). The ALB is the Pulumi stack's; its access logs are off until that stack turns them on with this bucket and prefix `alb`. |
| `modules/private-ingest.nix` | The private path into OTLP ingest for other AWS accounts (`settings.privateIngest`): two /27 subnets of its own in us-east-2a and 2b, an internal Network Load Balancer there with a security group, a TLS listener on 443 with the stack's certificate (it names `otlp.macro-internal.com`), the IP target group `obs-k8s-otlp-private` (edge pods, port 8080, health check `/healthz`), the security group rules NLB → pods, a PrivateLink endpoint service (acceptance required, only `allowedPrincipals`, also offered in `supportedRegions`) and a no-healthy-target alarm. See "Private ingest". |
| `modules/alarms.nix` | At the switch (`settings.switched`), per target group: no healthy target, and target 5xx, to the stack's alarm topic. Forgejo's only once `settings.forgejo.serving` is on. |
| `modules/firehose.nix` | In us-east-1 (production's region, provider `aws.production`): the Amazon Data Firehose stream `observability-cloudwatch-logs`, which posts CloudWatch Logs subscription data to `https://otlp.macro-internal.com/awsfirehose/api/v1/push` (gzip, at least every 60 s, retried 5 minutes), its access key secret `observability/firehose-access-key` (value set by hand, "Secrets"), the failed-records bucket `macro-observability-k8s-firehose-failed` (14 days) and its error log group; the delivery role, and the role CloudWatch Logs passes in a subscription filter (`observability-k8s-cloudwatch-logs`). |
| `modules/ecs-events.nix` | In us-east-1 (provider `aws.production`): an EventBridge rule for every ECS task that stops (`ECS Task State Change`, `lastStatus` `STOPPED`), the log group `/aws/events/ecs-task-stopped` (14 days) it writes to with the resource policy that lets it, and that group's subscription filter to the Firehose stream, so stop codes, stopped reasons and container exit codes reach Loki (`service_name="aws-events-ecs-task-stopped"`). |
| `modules/outputs.nix` | Names and ARNs the cluster layer needs; `nix run .#tofu -- main output`. |

`settings.nix` holds every value; change it there, not in the modules.

### Read from the Pulumi stack, never changed

`modules/existing.nix` looks up, as data sources, the VPC and ALB (by their
`project`/`environment` tags), the 2a private subnet (by CIDR), the NAT and
the private route table, the HTTPS listener, the `macro-internal.com` zone, the
`observability-prod-alerts` topic and the `observability/prod` secret
(metadata only), the host's Loki and Tempo buckets (by name prefix among the
stack's tagged buckets) and, for the Mimir backfill, the host's instance role
(through the stack's one running instance).
OpenTofu only adds resources next to them: route table associations, one
egress rule on the ALB's security group, which, like the stack's own
`observability-alb-to-host` rule, Pulumi does not manage inline, and at the
switch the listener rules (priorities 10 to 13; Pulumi has 1 and 2) and, for
`argo.` and `git.macro-internal.com`, a DNS record, its certificate's validation record
and a listener certificate each, plus,
while `mimirBackfill.enable` is on, a statement in Mimir's bucket policy for
the host's role. Before the switch nothing in this layer changes how the
host is served. The Loki and Tempo roles may read and write the host's
buckets from the first apply, but nothing uses that until the switch.
The cluster security group's ingress rule references the ALB's security
group, so a Pulumi change that replaces that group fails until this rule is
removed first.

## Contract with the cluster layer

- Pod Identity service accounts: `observability/{loki,tempo,mimir,grafana,cloudwatch-metrics}`,
  `external-secrets/external-secrets`, `kube-system/aws-load-balancer-controller`,
  `kube-system/ebs-csi-controller-sa` (bound by the EBS CSI add-on),
  `forgejo/forgejo` and `kube-system/cluster-autoscaler`. Each role
  trusts only its own namespace and service account in this cluster. Forgejo's
  runner pods get none.
- Grafana may read CloudWatch metrics in us-east-1 and us-east-2, run
  CloudWatch Logs Insights queries (read-only) on the log groups in
  `settings.grafanaLogGroups` (us-east-1), and publish to the alarm topic. A
  rule on another log group adds it there first.
- cloudwatch-metrics (an Alloy copying CloudWatch metrics into Mimir) may read
  CloudWatch metrics and resource tags in us-east-1, nothing else.
- External Secrets may read `observability/prod`, the RDS-managed Grafana
  database secret (`grafana_db_secret_arn` output), any secret under
  `observability/k8s/` (for cluster-only secrets such as Argo CD's deploy key),
  every secret under `forgejo/` and the RDS-managed Forgejo database secret
  (`forgejo_db_secret_arn`).
- The load balancer controller may only describe and register/deregister
  targets in this layer's target groups (the ALB's and `obs-k8s-otlp-private`): TargetGroupBinding only, no load balancers
  or security group management. Give it `--aws-vpc-id` and `--aws-region`:
  pods can't reach the node's instance metadata (hop limit 1). The same holds
  for every AWS client in the cluster: give Loki, Tempo, Mimir and External
  Secrets the region explicitly; if the EBS CSI controller can't find it, set it
  in the add-on's configuration.
- Buckets: `buckets` has each backend's own; `host_buckets` the host's Loki
  (`logs`) and Tempo (`traces`) buckets, which the Loki and Tempo roles may also
  use. Point Loki and Tempo at `host_buckets` only at the switch, after the
  host's Loki and Tempo have stopped: two compactors on one bucket delete each
  other's blocks.
- The edge nginx Service is the only ALB target: IP targets, port 8080, health
  check `GET /healthz` → 200, one TargetGroupBinding per target group.
  The ALB is enabled only in us-east-2a and 2b (`edge_zones` output) and sends
  nothing to a target in 2c, so the edge pods need node affinity to those two
  zones, spread across both. NetworkPolicies must allow port 8080 from the
  ALB's subnets `10.88.0.0/24` and `10.88.1.0/24` (`alb_source_cidrs`): the
  VPC CNI's policies match addresses, not security groups.
- The private ingest NLB's target group is the edge's too
  (`private_ingest_target_group_arn`, binding `otlp-private`), in the same
  zones; NetworkPolicies must allow port 8080 from its subnets
  (`private_ingest_source_cidrs`, `10.88.48.0/27` and `10.88.48.32/27`).
- Grafana's database: `grafana_db_address`, port 5432, database and user
  `grafana`, password from the RDS-managed secret. Connect with TLS
  (`ssl_mode = require`, or `verify-full` with the RDS CA bundle): Postgres 17
  on RDS refuses unencrypted connections. RDS rotates that password
  once a year (`settings.grafanaDb.passwordRotation`, not the 7-day default),
  so Grafana must pick up a changed Secret (refresh it often, restart on change).
- Forgejo: the `forgejo` Service on port 3000 is the only target of
  `obs-k8s-forgejo` (its own TargetGroupBinding, not the edge's), health check
  `GET /api/healthz` → 200; its pods, like the edge's, run only in the ALB's
  zones and their NetworkPolicy allows 3000 from `alb_source_cidrs`. The
  `forgejo/forgejo` role may read and write `macro-forgejo` (`forgejo_bucket`)
  and nothing else; Forgejo reaches it as MinIO storage at
  `s3.us-east-2.amazonaws.com` with TLS and no access key. Its database is
  `forgejo_db_address`, port 5432, database and user `forgejo`, password from
  `forgejo_db_secret_arn` (rotated yearly, like Grafana's), TLS required. Its
  secrets are `forgejo/<name>` (`settings.forgejo.secrets`, `forgejo_secret_arns`).
  Only the repository volume's PVC should be in namespace `forgejo`: every
  volume there is backed up.
- The `ci` node group (`ci_node_group_name`): label `macro.com/pool=ci`,
  taint `ci=true:NoSchedule`, 1 to 8 nodes. The cluster-autoscaler discovers
  only Auto Scaling groups tagged `macro.com/cluster-autoscaler=ci`
  (`--node-group-auto-discovery=asg:tag=macro.com/cluster-autoscaler=ci`) and
  may change only those, so it never touches `observability-xlarge`. Give it
  `--aws-region` like every AWS client here.
- CloudWatch Logs: a log group in us-east-1 sends to Loki with a subscription
  filter to `firehose_stream_arn` with role `cloudwatch_logs_role_arn`. The
  stream posts to the edge's `/awsfirehose/api/v1/push`, which Alloy ingest
  serves on `macro.ingest.firehosePort` and checks against the OTLP token.

## Secrets

No secret value is in this config, its state, git or Nix, the same rule as the
host stack. RDS generates Grafana's database password into a secret it manages
(`manage_master_user_password`); the state holds only that secret's ARN. ACM
keeps its certificate's private key. `nix flake check` fails on any resource
type or argument that would carry a secret value (`aws_secretsmanager_secret_version`,
`password`, `secret_string`, ...).

Forgejo's secrets are set by hand too ("Forgejo"). One more value is set by
hand: Firehose's access key. This layer creates the secret
`observability/firehose-access-key` in us-east-1 without a value; it holds the
OTLP token (Doppler `observability/prd` `OTLP_TOKEN`, the cluster's
`otlp_token`) as `{"api_key": "<token>"}`. Create the secret first, set it, then
apply the rest:

```sh
nix run .#tofu -- main apply -target=aws_secretsmanager_secret.firehose_access_key
doppler secrets get OTLP_TOKEN --project observability --config prd --plain |
  jq -Rc '{api_key: .}' |
  aws secretsmanager put-secret-value --region us-east-1 \
    --secret-id observability/firehose-access-key --secret-string file:///dev/stdin
nix run .#tofu -- main apply
```

Alloy accepts one token at a time, and Firehose rereads this secret only now
and then. When the OTLP token changes, put the new one here first, wait several
minutes, then change the cluster's `otlp_token`. Posts in between are refused
(401) and retried for `retrySeconds`; those still refused after that land in
the failed-records bucket, which keeps them `failedDays` for inspection. There
is no replay: those events reach only Datadog.

## Forgejo

Forgejo's resources (`settings.forgejo`) come with an ordinary apply (steps 3
to 5 of "First apply"): the plan adds them and changes only the External
Secrets and load balancer controller policies in place. Then, in this order:

1. Set the secrets Forgejo needs before its first start. Each is a plain
   string except `google-oauth`:
   ```sh
   # `=`: a base64 value may start with `-`, which the CLI would take for a flag.
   put() { aws secretsmanager put-secret-value --region us-east-2 --secret-id "forgejo/$1" --secret-string="$2"; }
   b64url() { openssl rand -base64 32 | tr '+/' '-_' | tr -d '='; }
   put secret-key "$(openssl rand -hex 32)"
   put internal-token "$(openssl rand -hex 48)"
   put jwt-secret "$(b64url)"           # oauth2 JWT signing key
   put lfs-jwt-secret "$(b64url)"
   put admin-password "$(openssl rand -base64 24)"   # break-glass user forgejo-admin
   put metrics-token "$(openssl rand -hex 32)"
   put runner-secret "$(openssl rand -hex 20)"       # exactly 40 hex characters
   # A Google OAuth client (web application) whose redirect URI is the one
   # ../cluster/README.md gives for Forgejo's Google sign-in:
   put google-oauth '{"client_id":"<id>","client_secret":"<secret>"}'
   ```
   Changing `secret-key` later makes every stored credential unreadable;
   set it once.
2. In `../cluster/env/prod.nix` set `macro.forgejo.database` to
   `{ host = <forgejo_db_address>; secretArn = <forgejo_db_secret_arn>; }`
   (`nix run .#tofu -- main output`). Until then Forgejo runs no replicas.
3. Once Forgejo serves, create an API token for KEDA to read pending jobs
   with, as `forgejo-admin` through the CLI in the pod (`../cluster/README.md`
   "Forgejo runners"), then `put keda-token "<token>"`. The runners don't
   scale until it is set.
4. When `obs-k8s-forgejo` shows a healthy target, set `forgejo.serving = true`
   and apply: the plan adds its two alarms, nothing else.

## Tailnet

Git over SSH to Forgejo goes over a tailnet (Tailscale), not the internet:
the Tailscale operator in the cluster (`../cluster/README.md` "Tailscale")
puts Forgejo's SSH Service on the tailnet as the node `forgejo-ssh`, tagged
`tag:forgejo`, port 22. `ssh.git.macro-internal.com` is a public A record for
that node's tailnet address (`forgejo.ssh.tailnetAddress`), which routes only
from a device in the tailnet or one the node is shared into.

`settings.tailnet` names the tailnet and the secret with its operator's
OAuth client; the client decides which tailnet the operator joins. For now
it is an operator's own tailnet, whose policy is edited by hand
(`policyAsCode = false`); Macro's own tailnet replaces it ("Moving to another
tailnet").

**The tailnet's policy** must have:

- `tagOwners`: `tag:k8s-operator` owned by the admins (the operator's OAuth
  client is made with that tag), `tag:forgejo` owned by `tag:k8s-operator`;
- grants: members (`group:engineers`, or `autogroup:member` in a tailnet
  that is only engineers) and `autogroup:shared` to `tag:forgejo` on
  `tcp:22`, and nothing else to it;
- no allow-all (`"src": ["*"]`) and no rule with `tag:k8s-operator` or
  `tag:forgejo` as a source. The cluster holds an OAuth client that can make
  nodes with those tags; under an allow-all, they (or whoever obtains the
  client) reach every device in the tailnet on every port. Check this before
  the operator's secret is filled.

For Macro's tailnet that is `tailnet/policy.hujson`, applied with
`nix run .#tailnet-policy -- diff` (shows the change after Tailscale
validates it) and `-- apply` (refused while `policyAsCode` is false). It
reads an OAuth client with scope Policy File (write) from
`~/.config/tailscale-macro/policy.json` (`$TAILSCALE_POLICY_OAUTH`). Group
members are people, so they stay out of the repository: the file lists the
groups empty, the script keeps the live members of each, and everything
else in the live policy is replaced by the file. Add or remove an engineer
in the admin console (Access controls), nowhere else.

**The operator's OAuth client** (admin console > Settings > OAuth clients):
scopes Devices Core (write) and Auth Keys (write), tag `tag:k8s-operator`.
Put it in the secret as JSON, straight from the file it was saved to,
never through the terminal:

```sh
nix run .#tofu -- main apply -target=aws_secretsmanager_secret.tailscale_operator
aws secretsmanager put-secret-value --region us-east-2 \
  --secret-id observability/k8s/tailscale-operator \
  --secret-string file://$HOME/.config/tailscale-macro/operator.json
```

Then sync the cluster's `tailscale` application and Forgejo
(`../cluster/README.md` "Tailscale"). Once the node `forgejo-ssh` is in the
tailnet, set `forgejo.ssh.tailnetAddress` to its address (admin console >
Machines, or `tailscale ip -4 forgejo-ssh` on a device in the tailnet) and
apply: the plan changes the record `ssh.git.macro-internal.com` in place.

**People outside the tailnet** (another tailnet's users): share the node
`forgejo-ssh` with them (admin console > Machines > Share, or `POST
/api/v2/device/<id>/device-invites`); they accept the link signed in to their
own tailnet, and `autogroup:shared` lets them reach port 22.

### Moving to another tailnet

1. In the new tailnet, set the policy above (Macro's: `policyAsCode = true`,
   `nix run .#tailnet-policy -- apply`) and make the operator's OAuth client.
2. Put the new client in `observability/k8s/tailscale-operator` (above) and
   set `tailnet.name` here and `macro.tailscale.tailnet` in
   `../cluster/env/prod.nix`.
3. The operator and the proxy keep their old tailnet's node keys in Secrets
   in `tailscale`: delete them so both join the new one
   (`kubectl --context observability -n tailscale delete secret operator`
   and the proxy's `ts-forgejo-ssh-*` state Secret), then restart the
   operator (`kubectl ... -n tailscale rollout restart deploy/operator`);
   it recreates the proxy. Remove the old nodes from the old tailnet.
4. Set `forgejo.ssh.tailnetAddress` to the new node's address and apply.
   Git over SSH is down from step 3 until DNS has the new address (TTL 5
   minutes).

## Working on it

From this directory:

```sh
nix flake check              # render all configs, tofu validate each (offline), secret guard
nix build .#main && jq . result   # the rendered main config
nix fmt -- $(git ls-files '*.nix')
```

`nix run .#tofu -- <main|bootstrap> <tofu arguments>` copies a rendered config
into `.tofu/<config>/` (gitignored) and runs the flake's OpenTofu there, with the
AWS provider pinned by the flake. `tofu plan` needs credentials that can read
the Pulumi stack's resources in us-east-2 (EC2, ELB, Route 53, SNS, Secrets
Manager describe, EKS add-on versions, `tag:GetResources` for the host's
buckets, IAM `GetInstanceProfile` for the backfill), this layer's resources in
us-east-1 (`modules/firehose.nix`) and the state bucket. `ReadOnlyAccess` covers all of them.

## Preview

A plan without the state bucket, which writes nothing to AWS: review it before
the first apply. Read-only credentials are enough. Set `TF_VAR_public_access_cidrs`
from "First apply" step 3 first, then:

```sh
nix run .#tofu -- main version                 # creates .tofu/main/
echo '{"terraform":{"backend":{"local":{"path":"preview.tfstate"}}}}' > .tofu/main/override.tf.json
nix run .#tofu -- main init
nix run .#tofu -- main plan
rm -rf .tofu/main                              # before the real init
```

## First apply

Run by the operator after the go-ahead, with admin credentials for account
569036502058 and Nix. Creating the cluster takes about 15 minutes, the
Multi-AZ database up to 20.

1. Check the Kubernetes version. `settings.nix` has `1.37`; if a newer one is
   in standard support, use it:
   `aws eks describe-cluster-versions --region us-east-2 --query 'clusterVersions[].[clusterVersion,versionStatus]' --output text`
2. Create the state bucket (once). This plans 7 resources, applies them with
   local state after you answer `yes`, then moves that state into the bucket
   and confirms with a plan that shows no changes:
   ```sh
   cd infra/k8s/observability/aws
   nix run .#bootstrap
   ```
3. Say which addresses reach the API: the machines that will run `kubectl`.
   Cluster admin is not an input; it is the role in "Cluster access".
   ```sh
   export TF_VAR_public_access_cidrs='["<your public IP>/32"]'
   ```
4. Plan and review. Expect only additions (71) and no change or
   destroy:
   ```sh
   nix run .#tofu -- main init
   nix run .#tofu -- main plan -out=tfplan
   ```
5. Apply that plan:
   ```sh
   nix run .#tofu -- main apply tfplan
   ```
6. Check, from `nix develop` (it has `kubectl`), once your IAM user is tagged
   and set up as "Cluster access" says:
   ```sh
   # kubeconfig as "Cluster access" says (people: --profile; automation: --role-arn)
   kubectl get nodes -L topology.kubernetes.io/zone   # 6 Ready, two per zone
   kubectl get pods -n kube-system                     # aws-node, kube-proxy, coredns, ebs-csi, pod identity agent Running
   nix run .#tofu -- main output
   ```
   Nothing is served from the cluster yet: its target groups have no listener
   rule until the switch.

Later applies are steps 3 to 5. To upgrade Kubernetes, raise
`settings.cluster.version` by one minor version: one apply upgrades the
control plane, then the add-ons to that version's defaults and the nodes, one
at a time.

## Private ingest

Senders in other AWS accounts reach OTLP ingest without the internet through
`modules/private-ingest.nix`. The sender makes an interface endpoint to the
endpoint service (output `private_ingest_service_name`; from us-east-1 with
`service_region = "us-east-2"`) and a private hosted zone in its VPC that
answers `otlp.macro-internal.com` with that endpoint, so TLS still matches the
certificate. It authenticates as every sender does, with the OTLP bearer
token, and the edge serves it the same routes as through the ALB. Only
`settings.privateIngest.allowedPrincipals` may ask, and each connection waits
for acceptance:

```sh
id=$(nix run .#tofu -- main output -raw private_ingest_service_id)
aws ec2 describe-vpc-endpoint-connections --region us-east-2 \
  --filters Name=service-id,Values="$id" \
  --query 'VpcEndpointConnections[].[VpcEndpointId,VpcEndpointOwner,VpcEndpointState]' --output text
aws ec2 accept-vpc-endpoint-connections --region us-east-2 \
  --service-id "$id" --vpc-endpoint-ids <vpce-id from the allowed account>
```

Apply this module before the cluster renders the edge's binding
`otlp-private`: the load balancer controller's readiness gate holds every
new edge pod unready while its target group is missing. The cluster renders
it only with `macro.edge.privateIngest.enable` (`../cluster/env/prod.nix`,
on in prod since this module's apply), so on a new environment the cluster
side merges first with it off and flips it in a change of its own after this
apply.

## Cluster access

Cluster admin is one IAM role, `observability-eks-admin`. Its only AWS
permission is reading this cluster; its power is its EKS access entry. Who
may assume it is an IAM tag on their IAM user, so no person is named in this
repository (`settings.cluster.adminRole`, `adminTag`):

| Tag `observability-eks` | For | Assuming needs |
| --- | --- | --- |
| `admin` | people | an MFA session |
| `automation` | agents and scripts | nothing more |

Only IAM users qualify, not roles or federated sessions: a role session can
carry tags set by whoever assumed it, while a user's tags change only through
`iam:TagUser`. That makes `iam:TagUser` the right to become cluster admin:
keep it to IAM admins, and never grant it on a user's own ARN. An IAM admin
grants and revokes access by tagging:

```sh
aws iam tag-user --user-name <user> --tags Key=observability-eks,Value=admin
aws iam untag-user --user-name <user> --tag-keys observability-eks
```

Untagging stops new sessions; one already open keeps working until it
expires, within the hour. IAM's "Revoke active sessions" doesn't end it: EKS
checks the caller with `sts:GetCallerIdentity`, which no deny policy blocks.
To cut every admin off at once, delete the role's access policy association
(`aws eks disassociate-access-policy`); the next apply restores it.

The user's own IAM policy must also allow `sts:AssumeRole` on the role
(`AdministratorAccess` does), and its address must be in
`public_access_cidrs`. Then:

- **Automation**: `aws eks update-kubeconfig --region us-east-2 --name
  observability --alias observability --role-arn <the role's ARN>` (the user
  also needs `eks:DescribeCluster`, which `ReadOnlyAccess` has).
  `kubectl` assumes the role on every call.
- **People**: a profile in `~/.aws/config` that assumes the role with MFA,
  and `update-kubeconfig` with that profile instead of `--role-arn`. The CLI
  asks for the code when its cached session runs out. Unset any exported
  `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` and `AWS_SESSION_TOKEN` first:
  they override the profile, and `kubectl` then gets your user, not the role.
  ```ini
  [profile observability-eks]
  source_profile = <your profile>
  role_arn = arn:aws:iam::569036502058:role/observability-eks-admin
  mfa_serial = arn:aws:iam::569036502058:mfa/<your MFA device>
  ```
  ```sh
  aws eks update-kubeconfig --region us-east-2 --name observability \
    --alias observability --profile observability-eks
  ```

## The switch

The cluster takes over `grafana.` and `otlp.macro-internal.com` once it has been
tested through `kubectl port-forward`. The full runbook, with the host and
cluster steps, is in `infra/k8s/observability/cluster/README.md`. This layer's part:

1. Set `switched = true` in `settings.nix` and apply (steps 3 to 5). The plan
   adds two listener rules (priorities 10 and 11) and four alarms, nothing
   else. Set `mimirBackfill.enable = true` in the same change if the host is
   to copy its Prometheus history in: the plan then also changes Mimir's
   bucket policy in place, to let the host's role list and write
   `blocks/anonymous/`; turn it off again once the copy is done. No traffic
   moves: the Pulumi stack's priority-1 rule still matches both hostnames.
2. Wait until both target groups show healthy targets. The ALB health-checks a
   target group only once a listener rule uses it, so before this apply its
   targets show `unused`:
   ```sh
   for tg in obs-k8s-grafana obs-k8s-otlp; do
     arn=$(aws elbv2 describe-target-groups --region us-east-2 --names "$tg" --query 'TargetGroups[0].TargetGroupArn' --output text)
     aws elbv2 describe-target-health --region us-east-2 --target-group-arn "$arn" --query 'TargetHealthDescriptions[].TargetHealth.State' --output text
   done
   ```
3. The Pulumi stack drops its priority-1 rule for `grafana.` and `otlp.`; from
   then on the ALB sends them here. The same change removes the host's target
   group behind that rule and its `observability-ui` alarm, which would
   otherwise breach on missing data. Apply it only with the four `--target`s of
   the cluster runbook's step 5: main's stack also narrows the host role and
   replaces the host with the GoAlert-only image, and a plain `pulumi up` would
   do both before the host's Loki, Tempo and Prometheus are drained.

Going back is more than restoring the Pulumi rule once Loki and Tempo use the
host's buckets: the cluster runbook's "Going back" stops the cluster's Loki
and Tempo before the host's start again. This layer can stay switched.

## Removing it

Buckets and the databases have `prevent_destroy`, and the databases also have
deletion protection, so `tofu destroy` stops on them. To remove everything,
take those guards out in a reviewed change first; destroying a database
leaves a final snapshot `observability-grafana-final` or
`observability-forgejo-final`. Forgejo's backup vault must be emptied of its
recovery points before it can go.

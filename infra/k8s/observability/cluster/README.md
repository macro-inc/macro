# Observability cluster contents

Everything that runs on the observability EKS cluster (`observability`,
us-east-2), written as [nixidy](https://github.com/arnarg/nixidy) modules and
rendered to plain YAML under `manifests/prod/`. Argo CD on the cluster reads
`manifests/prod/` from `main` and applies it, so merging a change here deploys
it. The cluster itself, its IAM and the Pod Identity associations are
OpenTofu under `../aws/`.

```
modules/*.nix ──nix run .#render──▶ manifests/prod/ (committed) ──main──▶ Argo CD ──▶ cluster
```

## What runs

| Application | Namespace | What it is |
| --- | --- | --- |
| `apps` | `argocd` | The app of apps: one Application per directory below. Applied once by hand (bootstrap); it is in `apps/` itself, so from then on it manages itself too. |
| `argocd` | `argocd` | Argo CD, managing itself. Every Application syncs with prune and self-heal, automatically while `macro.cluster.autoSync` is on (below), except `forgejo`, `keda`, `cluster-autoscaler`, `forgejo-runners` and `tailscale`, which are synced by hand. UI and API at `argo.macro-internal.com`, Google sign-in, read-only ("Argo CD" below). |
| `cert-manager` | `cert-manager` | Issues the load balancer controller's webhook certificate. |
| `aws-load-balancer-controller` | `kube-system` | Registers pods in ALB/NLB target groups (`TargetGroupBinding`). Creates no load balancers: no IngressClass, Service controller, Service mutator or Ingress validation, and its role can only register targets. |
| `external-secrets` | `external-secrets` | External Secrets Operator and the `secrets-manager` ClusterSecretStore over the Secrets Manager secret `observability/prod`. Only cluster admins can create stores (namespace `edit` and `admin` can't), since a store without credentials reads with the operator's. |
| `storage` | `kube-system` | The default `gp3` StorageClass (EBS CSI, encrypted, expandable). |
| `observability-namespace` | `observability` | The namespace the backends and Grafana run in, default-deny NetworkPolicies and the policies they share. |
| `alloy-node` | `alloy` | One Alloy per node for the cluster's own node, kubelet, cAdvisor and pod-log telemetry. Sends to Mimir and Loki. |
| `loki` | `observability` | Loki, three single-binary replicas, logs in S3. |
| `tempo` | `observability` | Tempo (tempo-distributed), three ingesters, traces in S3; its metrics generator keeps recent blocks for TraceQL metrics. |
| `mimir` | `observability` | Mimir, three monolithic replicas, metrics in S3, in place of the host's Prometheus. |
| `reloader` | `observability` | Restarts a Deployment when a Secret it names in `secret.reloader.stakater.com/reload` changes (Grafana's and Forgejo's rotated database passwords), in `observability` and, once it runs, `forgejo`. |
| `grafana` | `observability` | Grafana, two replicas on RDS Postgres with HA alerting between them, provisioned from the host's `nixos/grafana-provisioning`. Sends no notification until the switch, except the watchdog heartbeat (below). |
| `edge` | `observability` | nginx, the only target of the ALB and the private ingest NLB: Grafana and Argo CD by hostname, OTLP to `alloy-ingest`, basic-auth remote write and Loki push. Runs only in the ALB's zones. |
| `query-gateway` | `observability` | nginx between Grafana's datasources and the backends: only query endpoints and methods pass, and Grafana's alert state history push. |
| `alloy-ingest` | `observability` | Three Alloys, one per zone, running the host's `nixos/ingest.alloy`: check the OTLP token, send logs to Loki, metrics to Mimir and traces to the sampler. |
| `derived-metrics` | `observability` | Two Alloys that compute the metrics Datadog derives from spans and write them to Mimir ("Derived metrics"). |
| `cloudwatch-metrics` | `observability` | One Alloy that copies prod CloudWatch metrics the dashboards read into Mimir: today the SLO load balancer counts ("CloudWatch metrics"). |
| `alloy-sampler` | `observability` | Three Alloys that each see whole traces: count span metrics and service graphs, keep or drop each trace, send the kept ones to Tempo ("Trace sampling" below). |
| `forgejo` | `forgejo` | Forgejo, Macro's git forge with Actions, at `git.macro-internal.com`: one replica behind the ALB, on its own RDS Postgres, repositories on a gp3 volume, everything else in S3 ("Forgejo" below). 0 replicas until its database is set; synced by hand only. |
| `keda` | `keda` | KEDA, which starts a Forgejo Actions runner Job for each job waiting in Forgejo ("Forgejo runners" below). ScaledJobs only: no metrics API server. Synced by hand only. |
| `cluster-autoscaler` | `kube-system` | Grows the `ci` node group from zero for runner pods and removes an idle node after 15 minutes. Touches no other node group. Synced by hand only. |
| `forgejo-runners` | `forgejo-runners` | The runners' ScaledJobs: the cluster's (one `forgejo-runner one-job` and a privileged Docker daemon per pod, on `ci` nodes) for the default labels, and Namespace's for an opt-in label; and the cluster runners' shared cache server ("Forgejo runners"). Synced by hand only. |
| `tailscale` | `tailscale` | The Tailscale operator: puts Forgejo's SSH Service on a tailnet as the node `forgejo-ssh`, the only way to Git over SSH ("Tailscale"). Pod Security `privileged` (its proxies need kernel networking). Synced by hand only. |

Charts are pinned in `charts/<repo>/<chart>/default.nix` (version and hash).

## Commands

Run from this directory.

| Command | What it does |
| --- | --- |
| `nix run .#render` | Renders the modules into `manifests/prod/`, the derived metrics' `MAPPING.md` and the Datadog monitors' `MAPPING.md` (host stack, `grafana-provisioning/datadog/`). Commit the result with the change. |
| `nix run .#check` | Fails when either differs from a fresh render, then validates. CI runs this (`observability_cluster.yml`). |
| `nix run .#validate` | Validates the manifests strictly with kubeconform: core kinds against the Kubernetes schemas for the cluster's version, custom resources against the CRDs being installed. |
| `nix run .#kind-smoke` | Bootstraps the pushed branch onto a throwaway kind cluster and waits for the applications. Every application must sync and be healthy except those that need AWS: `aws-load-balancer-controller` (VPC lookup), `external-secrets` (the ClusterSecretStore), `loki`, `tempo` and `mimir` (gp3 volumes and S3), and `grafana`, `edge`, `alloy-ingest` and `query-gateway` (their secrets), `keda` and `forgejo-runners` (their Forgejo secrets; the runner cache's gp3 volume) and `cluster-autoscaler` (AWS credentials); `edge` may also stay unsynced (its TargetGroupBindings need the controller's webhook). Pass `--delete` to remove the cluster afterwards. |
| `nix run .#bootstrap -- --context <ctx>` | The one-time bootstrap below. |
| `nix run .#backfill-alb` | Copies past SLO load balancer counts from CloudWatch into Mimir ("CloudWatch metrics"). |

## Bootstrap (once, after the cluster exists)

Argo CD can't install itself on an empty cluster. Once `../aws/` has created the
cluster and its Pod Identity associations, and this directory is on `main`, run
this from a clean checkout of `main` (the script refuses anything else):

```sh
# kubeconfig with context `observability`: ../aws/README.md "Cluster access"
nix run .#bootstrap -- --context observability
```

`bootstrap` installs Argo CD from `manifests/prod/argocd/` with server-side apply
as Argo CD's own field manager, waits for it, and applies
`manifests/prod/apps/Application-apps.yaml`. From then on Argo CD syncs
everything from `main`, Argo CD and the `apps` Application included; nothing is
applied by hand again.

On a new cluster, set `macro.cluster.autoSync = false` in `env/prod.nix`,
render and merge it before the bootstrap (prod ran its first rollout that way).
`apps` still syncs itself, but it holds only the Application objects; every
other application shows what it would change and applies nothing until
someone syncs it. Read each diff, then sync `external-secrets` (its CRD
comes first: `argocd` has an ExternalSecret), `argocd` (until then the
bootstrap's copy runs), and the rest in the order of the table above.

The UI is read-only (below), so sync with the CLI as a cluster admin, which
talks to the cluster through kubectl and needs no Argo CD login. It uses the
context's namespace, so set that to `argocd` once:

```sh
kubectl config set-context observability --namespace argocd
a="nix shell nixpkgs#argocd -c argocd --core --kube-context observability"
$a app list
$a app diff argocd/cert-manager
$a app sync argocd/cert-manager
```

Then a change sets `autoSync = true`, and merging deploys from then on. Prod
has it on.

The local `admin` account is off (`admin.enabled = false`), so the install's
`argocd-initial-admin-secret` is useless; delete it after the bootstrap
(`kubectl --context observability -n argocd delete secret argocd-initial-admin-secret`).

The repository is private, so Argo CD clones it over SSH (shallow, `depth: 1`)
with a read-only deploy key: `argocd_repo_ssh_key` in `observability/prod`,
through the ExternalSecret `argocd-repo-macro-internal`
(`modules/platform/argocd.nix`). That ExternalSecret only arrives with Argo
CD's first sync of itself, so `bootstrap` seeds the same Secret from the key
first (it needs AWS credentials for the account, also under `kind-smoke`),
and the ExternalSecret takes it over.

### Moving Argo CD to macro-internal on the existing cluster

A cluster bootstrapped from the public repository keeps reading it: its `apps`
Application is the one thing no sync of `main` can change, since it reads
its own definition from the old repository. Once the switch is on
macro-internal's `main`, as a cluster admin (with `a` from "Bootstrap" above):

1. Re-point the app of apps from `main`'s render, which also turns its
   auto-sync back on:
   ```sh
   kubectl --context observability apply --server-side --force-conflicts \
     --field-manager=argocd-controller \
     -f infra/k8s/observability/cluster/manifests/prod/apps/Application-apps.yaml
   ```
   `kubectl -n argocd get application apps -o jsonpath='{.spec.source.repoURL} {.spec.syncPolicy.automated}'`
   shows `git@github.com:macro-inc/macro-internal.git` and
   `{"prune":true,"selfHeal":true}`.
2. `$a app sync argocd/apps`, then the applications synced by hand:
   `$a app sync argocd/forgejo argocd/keda argocd/cluster-autoscaler argocd/forgejo-runners`.
   A hand-made `--revision` or source patch on any of them is replaced by
   `main`.
3. Every Application reads `main` there:
   `kubectl -n argocd get applications -o custom-columns=N:.metadata.name,R:.spec.source.repoURL,T:.spec.source.targetRevision`
   shows only `git@github.com:macro-inc/macro-internal.git` and `main`.
4. `kubectl -n argocd get externalsecret argocd-repo-macro-internal` is
   `SecretSynced`, and the Secret of that name has an ownerReference to it
   (External Secrets adopts a Secret applied by hand). If it reports the
   Secret as owned by something else, delete the Secret; it comes back within
   a minute.
5. The chart's old `argocd-repo-macro` Secret (public URL) is gone:
   `kubectl -n argocd get secret argocd-repo-macro` reports NotFound.
6. `$a app diff argocd/<app>` prints nothing for every application.
7. `../aws`: `nix run .#tofu -- main plan` with no variables shows no change
   except the known `private_ingest` `supported_regions` drift.

## Argo CD

The UI and API are at https://argo.macro-internal.com: the ALB (listener rule,
DNS record and certificate from `../aws/` settings `hosts.argocd`) → the edge
→ `argocd-server`, plain HTTP inside the cluster (`server.insecure`).

- **Sign-in** is Google only, through Argo CD's Dex
  (`modules/platform/argocd.nix`), for accounts in `macro.com`: Dex rejects
  any account without that hosted domain. It uses Grafana's Google OAuth
  client (`google_client_id`, `google_client_secret` in `observability/prod`,
  through the ExternalSecret `argocd-google`), whose authorized redirect URIs
  must include `https://argo.macro-internal.com/api/dex/callback`.
- **Everyone is read-only** (`policy.default: role:readonly`): applications,
  diffs, history, resources and pod logs, with Secret values masked, plus a
  refresh (re-reading `main`), which changes nothing. Nothing grants more. Changes ship by merging to `main`; anything else (a manual sync, a
  rollback) is a cluster admin with `argocd --core` ("Bootstrap").
- **No local accounts**: `admin.enabled = false`.
- The ALB alarms see only the edge, so after any change to sign-in (the OAuth
  client, `dex.config`, the hostname), sign in once in a browser.
- The CLI signs in through the browser:
  `argocd login argo.macro-internal.com --sso --grpc-web`.

## What `../aws/` must provide

- An EKS cluster named `observability` in us-east-2, Kubernetes 1.37
  (`env/prod.nix`), with the EBS CSI driver and the Pod Identity agent add-ons.
- A VPC tagged `project=observability`, `environment=prod`: the load balancer
  controller finds it by tag, because pods can't reach IMDS.
- For Forgejo: the RDS instance `observability-forgejo`, the bucket
  `macro-forgejo`, the empty `forgejo/*` secrets, the target group
  `obs-k8s-forgejo` (port 3000, health check `/api/healthz`) with its
  listener rule, certificate and DNS for `git.macro-internal.com`, and the
  ALB's security group rules to the cluster on 3000 ("Forgejo").
- Pod Identity associations for these service accounts:

  | Namespace | Service account | Needs |
  | --- | --- | --- |
  | `kube-system` | `aws-load-balancer-controller` | the controller's IAM policy |
  | `kube-system` | `ebs-csi-controller-sa` | EBS CSI |
  | `external-secrets` | `external-secrets` | read `observability/prod`, Grafana's and Forgejo's RDS-managed database secrets, and every secret under `forgejo/` and `observability/k8s/` (Argo CD's deploy key, the Tailscale operator's OAuth client) |
  | `observability` | `loki`, `tempo`, `mimir` | read and write their own bucket (below) |
  | `observability` | `grafana` | CloudWatch read, `sns:Publish` on the alerts topic |
  | `observability` | `cloudwatch-metrics` | CloudWatch metrics and resource tags read in us-east-1 |
  | `forgejo` | `forgejo` | read and write the bucket `macro-forgejo` (Forgejo also lists it and reads its versioning at startup) |
  | `kube-system` | `cluster-autoscaler` | describe Auto Scaling groups, instance types and launch templates; change only the `ci` group (by its tag) |

- A managed node group `ci` for the runners (amd64, m7a.2xlarge, min 1,
  max 8, root volumes of at least 200 GiB: each runner pod's Docker keeps
  images and containers in a runner slot on the node, "Node caches"), with the
  Kubernetes label `macro.com/pool=ci` and the taint `ci=true:NoSchedule`.
  Its Auto Scaling group carries the tag `macro.com/cluster-autoscaler=ci`,
  by which the autoscaler finds it, and the node-template tags
  `k8s.io/cluster-autoscaler/node-template/label/macro.com/pool=ci` and
  `k8s.io/cluster-autoscaler/node-template/taint/ci=true:NoSchedule`, without
  which it can't scale up from zero.
- Secrets Manager secrets `forgejo/runner-secret` and `forgejo/keda-token`
  (plain text), readable by External Secrets' role.

## Backends

Loki, Tempo and Mimir (`modules/backends/`) each keep three copies of recent
data (replication 3, quorum 2), one replica per zone, and older data in their
own S3 bucket, so a rollout, a drained node or a lost zone loses neither
writes nor queries. Two parts keep one copy: Tempo's metrics generators and
Loki's pattern ingester each own a share of the spans or streams, so while a
replica is down its share of TraceQL metrics and log patterns is missing. Each pod keeps its WAL on a gp3 volume.

| Backend | Write | Query | Bucket |
| --- | --- | --- | --- |
| Loki | `loki:3100` `/loki/api/v1/push`, OTLP `/otlp` | `loki:3100` | `macro-observability-k8s-loki` |
| Tempo | `tempo-distributor` OTLP gRPC `:4317`, HTTP `:4318` | `tempo-query-frontend:3200` | `macro-observability-k8s-tempo` |
| Mimir | `mimir:8080` remote write `/api/v1/push`, OTLP `/otlp` | `mimir:8080/prometheus` | `macro-observability-k8s-mimir` |

**Traffic between zones** is billed per GB each way, and replication makes
most of it: every write goes to the replicas in the two other zones. The
backends compress what they replicate (snappy, gRPC), and the Services their
writers use (`alloy-ingest`, `loki`, `mimir`, `tempo-distributor`) send each
client to the replica in its own zone (`trafficDistribution: PreferSameZone`),
falling back to any while its zone has none. What still crosses zones is
replication, the trace-ID routing from ingest to the sampler, Alloy's sends
to `derived-metrics`, and queries. S3 goes through the VPC's gateway
endpoint, which has no transfer charge: the compactors' bucket traffic,
though the largest per pod, pays only S3's request prices. With writers in
two zones, Mimir's per-distributor rate limit lets through two thirds of
`ingestion_rate`, and Loki's of `ingestion_rate_mb`.

Full URLs are in `modules/backends/endpoints.nix`; other modules import them
from there. No tenant headers: Loki runs without auth (tenant `fake`), Tempo
and Mimir without multitenancy.

Retention (logs 30 days, traces 7, metrics 30), limits and features (pattern
ingestion, level detection, TraceQL metrics) come from the
single host's `infra/stacks/observability/nixos/backend-config.nix`, so the
two stay the same while both run; CI re-checks the render when it changes.

- **Loki** runs the chart's monolithic mode: every replica runs every
  component, so queries take memory from the pods that ingest. Each replica
  runs two subqueries at a time, one query at most four, and a subquery
  takes about ten chunks from S3 per batch; a long search over prod queues
  and runs slower instead of running the replicas out of memory.
- **Tempo** uses tempo-distributed 2.26.2 (Tempo 2.10), the last chart with
  the classic ingesters; later charts run Tempo 3, whose write path needs
  Kafka. Reads go through a hand-written memcached (`tempo-memcached`, its
  own service account) holding blocks' bloom filters and parquet footers and
  the query frontend's per-block search and tag results; Tempo falls back to
  S3 when it is down.
- **Mimir** is a hand-written StatefulSet with `-target=all`, because the
  mimir-distributed chart has no monolithic mode. It takes Prometheus remote
  write at `/api/v1/push` (Prometheus took it at `/api/v1/write`) and serves
  the Prometheus API under `/prometheus`.
  Its ruler evaluates recording rules only, from the `mimir-rules` ConfigMap
  (`macro.backends.mimir.ruleNamespaces`, a rule file per attribute, checked
  with promtool by `nix run .#validate`). The replicas share the groups out
  over the ruler's ring, reread the files every minute (`ruler.poll_interval`;
  Mimir's default is ten), and write the results
  back as series; rules sent to its API are refused. Alert rules stay
  Grafana's, so they route through GoAlert. `ts_of_first_over_time` and
  `ts_of_last_over_time` are turned on (experimental): when a series was
  first and last written in a range.

The node Alloy sends its metrics to Mimir and its logs to Loki, and scrapes
the backends', Alloy's and Grafana's own `/metrics` (`job="observability/<name>"`):
`macro.alloyNode`, set in `modules/backends/default.nix`. Grafana logs every
request (`router_logging`); in those lines the node Alloy replaces the
signed-in user's email and drops the referer's query string. The `Grafana
performance` dashboard (`/d/grafana-performance`) reads both: latency by
handler, datasource and plugin from the metrics, and by dashboard from the
request log's `referer`. The edge answers 404 on `/metrics`, which Grafana
serves without sign-in.

## Forgejo runners

Two backends run side by side, chosen by a job's `runs-on` label, each its
own KEDA ScaledJob and its own runner registration (a registration's labels
are the last ones a runner declared, so two label sets can't share one):

| Labels | ScaledJob | Registration | Where |
| --- | --- | --- | --- |
| `ubuntu-24.04` (`labels`) | `forgejo-runner` | `cluster` (`forgejo/runner-secret`) | this cluster's `ci` nodes, Docker-in-Docker |
| `namespace-amd64-8x16` (`namespaceCloud.labels`) | `forgejo-runner-namespace` | `namespace` (derived from the runner secret) | a Namespace instance per job |

The cluster is the default and the fallback. Namespace is off
(`namespaceCloud.enable = false`): connect's CI measured slower there (9 to
10 minutes against 6 on a warm cluster, mostly the cache below), and it needs
a workspace token. Turned on, a workflow opts in with
`runs-on: namespace-amd64-8x16`.

### Namespace

On Namespace (namespace.so):

```
Forgejo ◀── waiting jobs ── KEDA ── one Job per job ──▶ launcher pod ── nsc run ──▶ Namespace instance (8 vCPU, 16 GiB)
                                                                                     forgejo-runner one-job + Docker
```

- **The launcher pod** (alpine, on an arm64 node, restricted) downloads a
  pinned `nsc`, then `nsc run`s the runner image with Docker on its own
  ephemeral instance (`namespaceCloud.machineType`, at most
  `namespaceCloud.duration`), passing the runner registration as
  environment variables, and waits until the instance is gone. The instance
  ends when the runner exits (one job, or `idleMinutes` without one).
  Deleting the pod (a cancelled scale-down) destroys the instance.
- **On the instance** jobs run as below: in the job image, in the instance's
  Docker on its host network, so `docker run --publish 127.0.0.1::port`
  works. `actions/cache` goes to the runner's own cache server on the
  Namespace cache volume `forgejo-ci` (`namespaceCloud.cacheVolume`): each
  instance starts from the last copy committed by an instance whose runner
  exited 0. The runner reaches Forgejo at its public URL.
- **Credentials**: the launcher reads `forgejo/nsc-token`, the JSON file of
  a revocable Namespace **workspace** token that a workspace admin makes
  (not a personal `--user` token, which the user can't revoke and which acts
  as them), with only the grants the launcher uses (`nsc run --wait`,
  `nsc list`, `nsc destroy`): `nsc token create --name forgejo-runners
  --expires_in 8760h --grant
  '{"resource_type":"instance","resource_id":"*","actions":["create","destroy","get","list","wait"]}'
  --token_file token.json`, then `aws secretsmanager put-secret-value
  --region us-east-2 --secret-id forgejo/nsc-token --secret-string
  file://token.json`. Check it with one launcher before relying on it: a
  missing grant shows as `nsc run failed` in the launcher's log. The runner secret is an `nsc run` environment variable, visible to
  the Namespace workspace. Instances carry no AWS credentials.
- **Registration**: the ExternalSecret `forgejo-runner-namespace` derives
  its 40-hex secret from `forgejo/runner-secret` (sha256 of
  `<secret>/namespace`, first 40), registered as `namespace` ("Bringing the
  runners up", step 2).
- **The cache rarely hits**: a Namespace cache volume is a fork of its
  tag's last committed generation, and an instance that exits 0 commits its
  whole volume as the next one, last write wins. The runner's cache server
  keeps one `bolt.db` index and its blobs there, so of N parallel jobs that
  save different keys only one job's entries survive. Commits also appear
  minutes later and per node. Jobs that depend on `actions/cache` (Rust)
  therefore stay on the cluster backend, whose shared cache server hits.
  Later options: point Namespace runners at the cluster's cache server
  exposed behind its secret, or give each job its own cache tag (workflow
  changes).
- **Cost**: Namespace bills per instance-minute (8x16: about $0.008 a
  minute).

### Cluster

Forgejo Actions jobs of the `macro` organization with the default labels run
on runners that exist only while there is work, on their own nodes
(`modules/forgejo-runners/`):

```
Forgejo ◀── waiting jobs (org API, every 15 s) ── KEDA ── one Job per job ──▶ runner pod (ci node)
                                                                   │
  cluster-autoscaler ── adds a ci node for a Pending pod, removes it 15 idle minutes later
```

- **A runner pod** is `forgejo-runner one-job` plus a privileged
  `docker:dind` native sidecar listening on the pod's loopback. Jobs run in
  that Docker on its host network, which is the pod's, so a test's
  `docker run --publish 127.0.0.1::port` is reachable on 127.0.0.1, and
  `DOCKER_HOST` points the job at the same daemon. Labels: `ubuntu-24.04`, in
  catthehacker's weekly rebuild of GitHub's Ubuntu 24.04 image with Node,
  rustup, git and the Docker CLI (`images.job`, pinned by digest; bump the
  date and digest together). The pod asks for 3.7 CPUs and 12.5 GiB, so two fit
  on a node: an m7a.2xlarge has 7910m allocatable (8 CPUs less EKS's 90m
  kube-reserved), and the DaemonSets on it ask for about 240m (alloy-node
  60m, kube-proxy 100m, aws-node 25m, the Pod Identity agent and EBS CSI
  node about 55m), leaving 7670m for 2 × 3700m. At most 16 run at once (8 nodes), so
  a 16-job CI run doesn't queue. Runner
  pods are `safe-to-evict: false`, so the autoscaler never removes a node
  while a job runs on it. It runs one job, or gives up after 10
  minutes without one (another pod took it, or it was cancelled), and ends.
  The job image (about 1.5 GB) stays pulled in the pod's runner slot ("Node
  caches"): only the first job in a slot pulls it (about 40 s). One `ci` node
  stays up (`min = 1` in `../aws`); a job that needs another node waits two
  to three minutes for it to boot.
- **Workspace bind mounts** (`docker run -v $PWD/x:...`, compose
  `./x:...`): a job's workspace is a Docker volume, not a daemon path, so a
  small loop (`workspaceLinks` in `runners.nix`: a sidecar on the cluster, a
  helper container on Namespace) links `/workspace/<owner>/<repo>` on the
  daemon's filesystem to that volume's data within half a second of the job
  container starting.
- **Syncing is safe mid-run**: the ScaledJobs roll out `gradual`, so a
  changed ScaledJob leaves running Jobs alone (KEDA's default deletes them,
  failing every job in flight); new Jobs get the new spec.
- **KEDA counts** the organization's jobs, waiting and running, whose
  `runs-on` labels are all ours, and keeps that many runner Jobs. A job with
  another label waits for ever, and nothing starts for it.
- **Isolation**: the runner pods are the only pods that tolerate the `ci`
  taint. They have no AWS role and no service account token; their
  NetworkPolicy lets them reach DNS, Forgejo, the cache server and the
  internet, but not the VPC (10.88.0.0/16), the cluster's Services
  (172.20.0.0/16) or link-local addresses (`privateCidrs` in `env/prod.nix`).
  Actions checks out from Forgejo's public URL, through the NAT and the ALB.
  This holds only for jobs that stay in their containers: the Docker daemon
  is privileged and every job can use it, so a job, or anything it runs, can
  become root on its `ci` node. There it is outside the NetworkPolicy, can
  use the `ci` node role (`../aws`: worker, image pulls from the EKS add-on
  registry and network interfaces in this VPC only), and can read the shared
  runner registration of the other pod on its node, with which it could take
  later jobs (and their secrets) of any repository in the organization. The
  node Alloy runs on `ci` nodes too, with Forgejo's metrics token once Forgejo
  is enabled. That is the accepted cost of Docker-in-Docker: nothing else
  runs on `ci` nodes, and only the organization's repositories run jobs.
- **The cache**: one `forgejo-runner cache-server` (`forgejo-runner-cache`,
  100 GiB gp3) that every runner's cache proxy uses, so `actions/cache` and
  `Swatinem/rust-cache` hit whichever pod runs the job. Only runner pods may
  reach it. Its shared secret is derived from the runner secret by the
  ExternalSecrets, so the cache server never holds the runner's token.
- **Node caches**: below.
- **Metrics**: KEDA's operator serves Prometheus metrics on 8080 (the node
  Alloy may scrape it). `keda_scaler_metrics_value{namespace="forgejo-runners",
  scaledObject="forgejo-runner", type="scaledjob"}` is the number of jobs
  waiting or running (`forgejo-runner-namespace` for Namespace's); `keda_scaler_errors_total` counts failed polls.

### Node caches

Each `ci` node keeps caches in `/var/lib/forgejo-ci` (`nodeCache` in
`runners.nix`), so a job on a node that ran one before skips most of its
setup:

- **Runner slots** (`nodeCache.slots`, 3: two pods a node and one still
  terminating). A pod's Docker daemon claims a free slot by an `flock` it
  holds until the pod ends, and keeps its data root there: the job image and
  any image a job pulls (Postgres, LocalStack) stay pulled for the next pod in
  the slot. With no free slot a pod runs cold, as before.
- **A Nix store per slot**: the slot's `nix/` is `/nix` in its jobs, and
  `NIX_CACHE_HOME` is `/nix/var/user-cache`. `cachix/install-nix-action`
  (single-user in a container) installs over it in a few seconds without
  copying what is there, and a flake dev shell built by an earlier job in the
  slot needs no downloads, no flake input fetch and (eval cache) no
  evaluation. One job a slot, so the single-user store is never shared at
  once. A job can write to it as root, so a later job in the slot trusts the
  earlier one's store as it trusts its Docker images (same trust boundary as
  "Isolation").
- **Disk bound**: before the daemon starts, a slot's Nix store over
  `nodeCache.maxNixGiB` (20) is wiped (it holds no GC roots a later job keeps,
  so that is what a GC would do); then, if the node disk (200 GiB) is over
  `nodeCache.maxDiskPercent` (70%) full, the pod wipes its slot (Nix store
  included), then the shared cache. After it starts, and before the runner may take a job, it
  prunes stopped containers, unused volumes and networks, dangling images and
  build cache over 5 GB. A new node starts empty.

**The contract jobs can rely on** (cluster backend, `runs-on: ubuntu-24.04`):

| What | Where | Shared with |
| --- | --- | --- |
| `CI_CACHE_DIR` | env var, `/ci-cache`; unset on any other runner (Namespace, GitHub) | |
| `$CI_CACHE_DIR/shared` | a directory kept on the node | every job on the node, at once |
| `$CI_CACHE_DIR/slot` | a directory kept in the pod's runner slot | no job at the same time: one job a slot |
| `/nix`, `NIX_CACHE_HOME` | the slot's Nix store and Nix's user caches | no job at the same time: one job a slot |

All start empty on a new node or after a wipe, and may vanish between any two
jobs; a job must work without them. Uses:

- Cargo's registry and git checkouts in `shared` (Cargo locks them, so
  concurrent jobs are safe), e.g. `mkdir -p "$CI_CACHE_DIR/shared/cargo" &&
  export CARGO_HOME="$CI_CACHE_DIR/shared/cargo"` with the toolchain on
  `PATH` from elsewhere (Nix, or rustup's `RUSTUP_HOME`), or symlink
  `~/.cargo/registry` and `~/.cargo/git` there.
- Cargo target directories in `slot`, one per job kind (they differ in
  profile and features): `export
  CARGO_TARGET_DIR="$CI_CACHE_DIR/slot/target/<repo>/<job>"`. Exclusive to the
  job, so no lock contention; a later job in the slot builds incrementally.
- Skip a restore-from-cache-server step (`Swatinem/rust-cache`,
  `actions/cache`) when the directory already holds what it would restore.

Nix: a job that runs `nix` from `/nix/var/nix/profiles/default/bin` when it
is there (with `/etc/nix/nix.conf` written: flakes on, `build-users-group =`)
can skip `install-nix-action` too; one that always runs the action still
works, a few seconds slower.

### Bringing the runners up

Once Forgejo runs and the organization `macro` exists, as a cluster admin
with AWS access to the observability account:

1. **Runner secret**: put 40 random hex characters in `forgejo/runner-secret`:
   ```sh
   aws secretsmanager put-secret-value --region us-east-2 --secret-id forgejo/runner-secret \
     --secret-string "$(openssl rand -hex 20)"
   ```
2. **Register it** on the server, once (idempotent: running it again updates
   the runner; a new secret needs it again):
   ```sh
   aws secretsmanager get-secret-value --region us-east-2 --secret-id forgejo/runner-secret \
     --query SecretString --output text | tr -d '\n' |
     kubectl --context observability -n forgejo exec -i deploy/forgejo -c forgejo -- \
       forgejo forgejo-cli actions register --secret-stdin --scope macro --name cluster
   ```
   The runner declares its labels when it starts; none are needed here.
   The Namespace runners' registration is derived from the same secret
   (once `forgejo-runners` is synced):
   ```sh
   kubectl --context observability -n forgejo-runners get secret forgejo-runner-namespace \
     -o jsonpath='{.data.runner-secret}' | base64 -d |
     kubectl --context observability -n forgejo exec -i deploy/forgejo -c forgejo -- \
       forgejo forgejo-cli actions register --secret-stdin --scope macro --name namespace
   ```
3. **KEDA's token**: as an owner of `macro` (the break-glass admin, through
   the CLI: "Forgejo"), create an access token with only `read:organization`,
   and put it in `forgejo/keda-token`. The org endpoint needs an owner's token; KEDA only
   reads the job queue with it.
4. Within an hour the ExternalSecrets pick both up (or `kubectl annotate
   externalsecret ... force-sync=$(date +%s) --overwrite` in `keda` and
   `forgejo-runners`). Run a workflow with `runs-on: ubuntu-24.04`: a Job
   appears in `forgejo-runners`, a `ci` node joins, and the job runs.
   `kubectl -n keda logs deploy/keda-operator` shows the scaler's errors, if
   any.

To rotate the runner secret, repeat 1, 2 and 4; running pods keep the old
one until they end.

## Adding a component

Grafana, ingest and the edge each come as one module under
`modules/` imported from `modules/default.nix`, as their own Application in the
`observability` namespace. Each one:

- brings its own NetworkPolicies for its traffic: the namespace denies
  everything else. DNS is already allowed; label a pod
  `observability.macro.com/aws-apis: "true"` to let it reach AWS APIs, S3 and
  the Pod Identity agent;
- reads secrets with an `ExternalSecret` against the `secrets-manager`
  ClusterSecretStore (`config.macro.cluster.secretStore`);
- uses a service account named in the table above, so Pod Identity applies.

Their pods reach the backends at the URLs in `modules/backends/endpoints.nix`;
label writers `observability.macro.com/telemetry-write: "true"` and readers
`observability.macro.com/telemetry-read: "true"` (`clientLabels` there).

## Derived metrics

Datadog computes metrics from spans and logs, which its monitors and dashboards read.
`modules/derived-metrics/` computes the same ones here:

```
alloy-ingest ── tap: spans and logs some metric reads, before sampling ──▶ derived-metrics ── OTLP, delta ──▶ Mimir
```

- `spans.nix` and `logs.nix` define them, with Datadog's meaning; `alloy.nix` turns the
  definitions into the tap and the application's Alloy configuration.
- [`modules/derived-metrics/MAPPING.md`](modules/derived-metrics/MAPPING.md)
  (generated) says what each Datadog metric and tag is called in Mimir and how
  to translate a query. Read it before porting a monitor.
- Error tracking (`errors.nix`) is one more metric, `macro.error_tracking.events`:
  every error span and error-or-worse log record of a backend service (not the
  browser, local stacks or CI), labelled by issue: service, operation (route,
  queue, span name, or the logging module), error type and the message's first
  line with credentials and values (numbers, ids, URLs, emails, quoted words)
  replaced, at most 160 characters. `issue` is a hash of those. Mimir's ruler
  records each issue's 5-minute counts and when it was first and last seen
  (rule namespace `errors`); Grafana's "Error tracking" dashboard reads them
  (`infra/stacks/observability/nixos/grafana-provisioning/error-tracking.nix`).
  New and spiking issues are the dashboard's to show, not alerts.
  A message is a label, which alerts drop: what the normalisation misses makes
  series, until the raw metric's 50k cap; the recording rules remember at most
  4000 prod issues and 1000 others, and an alert fires near either bound. An
  error that fails several nested spans is an issue per span.
- Not Loki's ruler: a rule would read every service's logs each minute, and a
  quantile of logs can't be summed over time.
- Not Tempo's metrics generator: it sees only the traces the sampler keeps and
  can measure nothing but a span's duration.
- The tap drops rather than waits: its queue holds 4 MiB at most and it gives up
  on what `derived-metrics` can't take for a minute. It isn't free: ingest copies
  each batch before the tap filters it, about a fifth more memory churn and CPU
  for a log batch (more for deeply nested ones). The cluster's ingest has twice the
  host's memory limit to make up for it; look here first if it refuses data. The
  tap forwards only the attributes the metrics read, and of those only strings
  (cut at 256 bytes), numbers and booleans, without events or links, and only the
  known phrases of a log's body, so no prompt or response text. Error tracking
  is the exception: of a backend service's error spans and error-or-worse log
  records it also forwards the status message, the exception events' type and
  message, and the body.
- Every 30 s each replica writes one delta sample per series that had any,
  stored as it comes (`otel_native_delta_ingestion` in Mimir, experimental): no
  counter resets, no first increment lost, a series that fires once a day counts.
  A distribution is one native histogram series.
- Cardinality: each replica writes its own series, so a metric has at most twice
  its label combinations. The widest labels are `tool` and, on the eight Outlook
  mailbox metrics, `link_id` (one per connected mailbox, by two flags). Mimir caps
  any one metric at 50k series (`max_global_series_per_metric`), so a metric
  stops growing at its cap but several together can still fill the total: watch
  `cortex_ingester_memory_series` when a sender is added.

## CloudWatch metrics

The SLO and on-call dashboards need prod's load balancer counts per target
group: requests, target 5xx, responses and responses within each service's
latency bound. Asking CloudWatch for them on every view took 210 CloudWatch
queries a load of both (150 for SLOs, 60 for On call), so
`modules/cloudwatch-metrics/` copies them into Mimir once, for the dashboards
to sum there:

```
CloudWatch (us-east-1) ── GetMetricData, every 150 s ──▶ cloudwatch-metrics (Alloy) ── remote write ──▶ Mimir
```

- What is copied, and what it is called in Mimir, is `albMetrics` in the host
  stack's `grafana-provisioning/slo/default.nix`; the target groups and bounds
  are `slo/objectives.nix`. `alloy.nix` turns them into the Alloy
  configuration.
- One sample per target group per 5-minute bucket, stamped with the bucket's
  start: query with `sum_over_time`, never `rate` or `increase`. A bucket is
  read once it is five minutes old, so the newest sample is 10 to 15 minutes
  behind; an instant query without a range finds nothing.
- Its Pod Identity association (`../aws/`) must exist before the pod starts:
  a pod started without it gets no credentials until it is recreated
  (`kubectl --context observability -n observability rollout restart
  deployment/cloudwatch-metrics`).
- One replica, replaced rather than rolled: two would write each bucket twice.
  After a restart it writes nothing for about 15 minutes (Alloy sends only
  samples newer than its start), and nothing it missed.
- `nix run .#backfill-alb` writes the same series for a past period (default
  29 days) through Mimir's 30-day out-of-order window. Run it after a service
  is added, a target group moves or a latency bound changes, or to fill a gap.
  It needs AWS credentials that read CloudWatch in us-east-1 and the `observability`
  kube context. It writes only the buckets Mimir doesn't have, up to half an
  hour ago: Mimir would take a second, different value for an old bucket and
  refuse one for a series' newest. Samples older than 13 hours may show in
  queries, and count as already there, only once Mimir has cut and uploaded
  them, up to about three hours later: run one backfill at a time, and not
  twice for the same period within that time.
- CloudWatch lists a metric up to 15 minutes after its first datapoint, and
  drops it after two weeks without one. A target group's first 5xx in two weeks
  can miss its first 10 to 15 minutes, which stay missing from Mimir until a
  backfill covers them.
- The alert rules still read CloudWatch (`slo/default.nix`, `rule`).
- Cost: about 70 metrics a scrape, $12 a month of GetMetricData.

## Grafana, the edge and ingest

```
ALB ─▶ edge ─┬─ grafana.* ──▶ grafana ──▶ query-gateway ──▶ Loki, Mimir, Tempo
NLB ─┘ (private ingest: other accounts over PrivateLink, same routes)
             ├─ /v1/{traces,logs,metrics} ──▶ alloy-ingest ─┬─ logs, metrics ──▶ Loki, Mimir (remote write)
             │                                             ├─ delta metrics ──▶ Mimir (OTLP)
             │                                             └─ traces ──▶ alloy-sampler ──▶ Tempo
             ├─ /awsfirehose/api/v1/push ──▶ alloy-ingest ──▶ Loki
             └─ /api/v1/write, /loki/api/v1/push (basic auth) ──▶ Mimir, Loki
```

CloudWatch Logs reach Loki through Amazon Data Firehose (`../aws`,
`modules/firehose.nix`): a log group in us-east-1, production's region, has a
subscription filter to the one Firehose stream there, which posts batches to
the edge with the OTLP token as its access key (a subscription can't cross
regions). `modules/ingest-firehose.alloy` turns each event into a log record of
its group (`service.name` is the group's name without `/aws/lambda/`,
`/aws/vendedlogs/` or a leading `/`, other slashes as dashes, and without the
`-prod` or `-dev` suffix, which becomes `deployment.environment`) and hands it
to the OTLP log path, so emails are hashed as in every other log. The group,
stream and function name are structured metadata (`aws_log_group_names`,
`aws_log_stream_names`, `faas_name`). An AWS WAF event (`aws-waf-logs-*`, the
requests WAF blocked or challenged) also gets the trace and span ID of its first
`traceparent` header, lower-cased as Datadog's WAF pipeline does: the caller's
trace, so the block shows in the browser's or the calling service's trace. A
first header that can't name a trace (a value that isn't a string, version
`ff`, an all-zero ID, anything after the flags in version `00`) gives none; a
later one isn't read. The event loses its client address:
`clientIp` and a rate-based rule's `limitValue` read `redacted`, and so does
every value of a header, custom key or rule match (`matchedData`) unless it is
a header kept as is (`host`, `user-agent`, `accept-*`, `content-type`,
`origin`, `x-forwarded-proto`, `x-forwarded-host`, `x-forwarded-port`, the
trace headers, `sec-fetch-*`, `sec-ch-ua-*`, ...; the full list is in the
module). Then any IPv4 or IPv6 address standing on its own is redacted (an IPv6 one
with an IPv4 tail as a whole), and so
is a run of digits, dots and colons that ends the body, so a record cut off
mid-value loses its addresses too; a version such as `Chrome/131.0.0.0` or
`312.1.0.34.111`, a time, WAF's own ARNs and account IDs stay. WAF's
logging config redacts credential headers, and the path and query string only
where AWS applies that to the event (see the cloud-storage-service
`WAF_RUNBOOK.md`), so `uri` and `args` can still show them. The patterns are
regular expressions over WAF's JSON, whose entries are flat: they allow whitespace, either field order and
other fields within an entry.

Firehose has its answer once the events are handed on: a batch the memory
limiter then refuses is lost, not retried (the limiter's
`otelcol_processor_incoming_items_total` minus `outgoing_items_total`, and the
error "failed to consume log entries"). Events from Firehose's own log groups
are dropped, so its delivery errors can't loop back through it.

### Trace sampling

`alloy-ingest` routes every span of a trace to one `alloy-sampler` replica by
its trace ID, over the headless Service's DNS. Each replica:

- counts `traces_spanmetrics_*` and `traces_service_graph_*` from every span,
  before anything is dropped. Series carry the replica's name in `sampler`, so
  sum across it. Span metrics break each service down by `endpoint` (a route
  with its method, a call's URL template, a topic, else the span's name),
  `peer` (who a call or message goes to: a host outside macro.com is a known
  provider's domain or `external`) and `http_response_status_code`;
  `modules/sampler/dimensions.nix` says how, and local and CI stacks get none
  of the three. Internal spans count there by service only; their names go to
  `traces_operations_*`, with `endpoint` set to the name. Their latency,
  `traces_spanmetrics_latency` (and `traces_operations_latency`), is a native
  histogram (`histogram_quantile(0.95, sum(rate(traces_spanmetrics_latency[5m])))`,
  no `_bucket`). `traces_versions_calls_total` counts calls by `service_version`
  for the services that set it, outside CI and local stacks. Each family keeps
  1,000 label sets per service on each replica (versions: 100 per version); past that, a
  service's spans count in one series with only `service` and
  `otel_metric_overflow="true"`;
- holds a trace 30 seconds, then keeps it if a policy in
  `modules/sampler/policies.nix` matches: from prod, every trace with an error,
  every served request of 1 s or more, and a tenth of the rest; from any
  environment, every `perf` and Outlook trace; from dev, CI and local stacks,
  everything, up to the caps below (low for each local service, since one
  failing in a loop sends as much as the rest of dev). An unnamed environment
  is sampled like prod. A span that arrives later follows a kept trace; one of
  a dropped trace is judged again, so a late error is still kept (that part of
  the trace only);
- caps each service within each group of policies, in sustained spans a second
  (a burst of at least 20,000 per replica passes first). A trace is charged to
  the service of its root span, or, when the root never arrives, to every named
  service in it, from a separate cap of half the size. A service over its cap
  loses traces while the others keep theirs. Services named in `policies.nix` have their own; the rest share
  `other`. Perf and Outlook traces have one cap each, shared by all. The caps
  bound what is stored, not what is held: spans of every service wait in the
  same memory, so a flood far above the sized load can push others out early.

Two things are approximate. When a replica starts or stops, about a third of
trace IDs move to another one, so a trace in flight can be in two parts, each
decided on its own; a retry after a replica dies abruptly counts and stores
spans twice for a few seconds. A graceful stop loses up to 30 seconds of the
replica's unflushed span metrics.

TraceQL metrics and Drilldown → Traces see only the sampled traces; use the
span metrics for rates and errors. An exemplar can point at a trace that was
dropped.

A load test targeting prod's busiest minute, 57,500 spans a second (synthetic,
about 1 KB each, sent from a pod through the ALB), ran on six nodes with two
ingest replicas. Over its ten minutes ingest accepted 58,000 spans a second on
average, with nothing refused, dropped too early or discarded by Tempo. Each
sampler held up to 42,000 traces in 3.3 GiB at most; the busiest node reached
8.8 of 14 GiB. One ingest replica took 44,000 spans a second on 1.9 cores, so
ingest now runs one replica per zone. On three nodes the same test ran one out
of memory at 45,000.

In both runs, two ingest replicas and then three, a few requests got no answer
within the client's 15 s: 0.004% and 0.007% of spans, in bursts of two
requests, with `499`s in the edges' logs (one edge in the first run, both in
the second) and nothing refused or failing behind them. Balancing ingest didn't change it, and the cause isn't known. OTLP
senders retry a timeout.

The "Observability cluster" alerts (below) fire on a trace dropped too early
(`NUM_TRACES` too small), refused spans (a memory limit reached) and failed
exports.

The edge and the query gateway are the full host's nginx rules, ported by
hand; Alloy ingest runs the host stack's `nixos/ingest.alloy` with the
cluster's addresses; Grafana runs the host's `grafana.nix` settings and
`grafana-provisioning`. A change to those host files changes this render too
(CI watches them).

Every one runs two replicas in different zones (ingest three, one per zone, so
each edge zone has its own) with a PodDisruptionBudget,
surge-first rolling updates, readiness probes and a `preStop` pause, so a
rollout or a drained node keeps a replica serving. None of this reserves room
in each zone: if a zone has none, its replica stays Pending, and the edge there
sends ingest to the other zones, unevenly (see the load test above). From the
switch on
(`macro.edge.albReadinessGate`), the edge's pods also carry the load balancer
controller's readiness gate: a new pod is ready only once the ALB sees it
healthy. Before the switch no listener rule uses the edge's target groups, so
the ALB never checks them and a gated pod would never become ready. The
private ingest NLB's target group (`../aws/` settings `privateIngest`,
binding `edge-otlp-private`) gates the pods the same way, so the binding is
rendered only with `macro.edge.privateIngest.enable` (`env/prod.nix`; on in
prod since the AWS layer created the target group, and a new environment turns
it on only after its AWS apply). The same switch adds its subnets to the edge's
NetworkPolicy (`macro.edge.privateIngest.sourceCidrs`).

**Notifications.** Only one Grafana may notify, and until the switch that
was the host's. `macro.grafana.notify = false` (`env/prod.nix`) mutes every
notification route, so rules evaluate and show state here but nothing reaches
GoAlert, SNS or anyone. The one exception is the watchdog: an always-firing
rule that pings a GoAlert heartbeat monitor every two minutes, so GoAlert pages if
this Grafana, its alerting or its path to GoAlert stops. The switch set
`notify = true`, and prod has it on. The cluster's own rules are the
"Observability cluster" group in `modules/grafana.nix`, sent to GoAlert notify
(they never page): Tempo compaction stalled for an hour, and data lost or
refused, each counted over the last ten minutes and firing once it lasts five
(fifteen for the samplers' span-metric writes). Lost or refused means Mimir,
Loki or Tempo discarding (series and rate limits; Loki above 100 refusals, each
replica counting the lines it refuses, and Tempo's per-trace size limit
above 200,000 spans in ten minutes, since senders' old lines and dev senders'
large traces come daily), the sampler
dropping traces too early, Alloy refusing, Alloy's exports failing, its remote
write over five minutes behind, or a share of batches failing: over 10% of
ingest's log records sent to Loki, or over 30% of the samplers' span metrics
written to Mimir. Those two count by share because Loki and Mimir answer 400
to a batch with one bad line or out-of-order exemplar and keep the rest, while
Alloy counts the whole batch as failed. Losses are summed scrape by scrape,
so a counter created at its first loss, or restarted under the same pod name,
counts in full.
Datadog's monitors run beside Datadog as shadow rules (folder
`Datadog shadow`, label `shadow=datadog`, the host stack's
`grafana-provisioning/datadog/MAPPING.md`): they route to GoAlert notify and
never page, even critical ones, until the paging moves over group by group.
A shadow whose Datadog monitor is shown to post the same alerts carries
`duplicate_delivery=datadog` and is muted until Datadog's notification is
retired.
SLO burn-rate rules (folder `SLOs`, label `shadow=slo`, the host stack's
`grafana-provisioning/slo/SLO.md`) are in shadow the same way; they are nearly half a
megabyte, so they live in their own ConfigMap (`grafana-alerting-slo`),
projected into the same provisioning directory. Grafana's home page is the
`On call` dashboard (`dashboards.default_home_dashboard_path`). Every rule's state changes also go to Loki (`{from="state-history"}`), through
the query gateway's one write path (basic auth, user `state-history`, password
`otlp_token`, which only Grafana's historian sends), so they can be compared
with Datadog's without the Grafana API. Muting covers notification policies only: a contact point's
**Test** button in the UI sends for real even while muted; don't press it
before the switch.

**Secrets.** From `observability/prod` (values in Doppler `observability/prd`):

| Key | Used by | Missing means |
| --- | --- | --- |
| `otlp_token` | `alloy-ingest` (bearer token), `edge` (basic-auth password of user `metrics`), `grafana` and `query-gateway` (state history's basic auth, user `state-history`) | none of them starts: no ingest and no Grafana |
| `google_client_id`, `google_client_secret`, `grafana_secret_key` | `grafana` | Grafana doesn't start |
| `goalert_grafana_integration_key`, `goalert_grafana_notify_integration_key` | `grafana` contact points | they fail once unmuted |
| `argocd_repo_ssh_key` | Argo CD's repository Secret | Argo CD can't read the repository; the cluster stays on the last synced state |
| `goalert_cluster_heartbeat_id` | the watchdog | it pings a URL that doesn't exist, and GoAlert never pages for it |

The database secret is the RDS-managed one (`macro.grafana.database.secret`);
RDS rotates it yearly (`../aws/`). The old password stops working at once,
so until Grafana has the new one, existing pooled connections keep working
but new connections fail. The ExternalSecret refreshes every minute and
Reloader then rolls Grafana surge-first; each old pod fails new connections
until it is replaced. So a rotation costs up to a minute plus the rolling
restart of failed new connections, once a year.

### Before Grafana runs

Grafana stays at 0 replicas until its database is set. Each step needs someone
with access to the system named:

1. **Database** (after `../aws/` is applied): set `macro.grafana.database.host`
   and `.secret` in `env/prod.nix` from the outputs `grafana_db_address` and
   `grafana_db_secret_arn`, render, and merge.
2. **Google sign-in for testing** (a Google Workspace admin): add
   `http://localhost:3000/login/google` as an authorized redirect URI of the
   OAuth client the host's Grafana uses. Until the switch
   `macro.grafana.localTesting` serves Grafana at that address;
   `https://grafana.macro-internal.com/login/google` is registered already.
3. **Watchdog** (a GoAlert admin): create a heartbeat monitor on the
   observability service, timeout 5 minutes, and put its ID as
   `goalert_cluster_heartbeat_id` in Doppler `observability/prd` and Secrets
   Manager `observability/prod`.
4. **Service accounts**: Grafana service accounts and their tokens live in the
   database, so they don't come over from the host; recreate the ones still
   in use and hand out the new tokens.
5. **GoAlert's Grafana path**: this Grafana's GoAlert contact points post to
   `POST /api/v2/grafana/incoming` on `oncall.macro-internal.com`. The host
   running before the switch answers 404 there; the GoAlert-only host lets it
   through, so they page only from the switch's step 8 on. The watchdog's
   heartbeat path passes on both.

### Testing before the switch

Nothing in AWS sends traffic to the cluster yet, and Loki and Tempo write to
the cluster's own buckets, so testing touches nothing the host uses. From a
machine with cluster access (`../aws/README.md` "Cluster access"):

- **Grafana**: `kubectl --context observability -n observability port-forward
  svc/grafana 3000:80`, open http://localhost:3000 and sign in with Google.
  Dashboards load; each datasource's **Test** passes (Connections, Data
  sources). Don't press **Test** on a contact point: it sends for real.
  Sign-in comes back to localhost because `macro.grafana.localTesting` is on.
- **Ingest through the edge**, as the ALB will send it. The edge pods are
  ready without the ALB (`macro.edge.albReadinessGate` is off until the
  switch):
  ```sh
  kubectl --context observability -n observability port-forward svc/edge 8080:8080 &
  token=$(aws secretsmanager get-secret-value --region us-east-2 --secret-id observability/prod \
    --query SecretString --output text | jq -r .otlp_token)
  now=$(date +%s%N)
  curl -fsS http://localhost:8080/v1/logs -H 'Host: otlp.macro-internal.com' \
    -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
    -d '{"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"switch-test"}}]},"scopeLogs":[{"logRecords":[{"timeUnixNano":"'"$now"'","body":{"stringValue":"switch test"}}]}]}]}'
  curl -fsS http://localhost:8080/v1/traces -H 'Host: otlp.macro-internal.com' \
    -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
    -d '{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"switch-test"}},{"key":"deployment.environment","value":{"stringValue":"dev"}}]},"scopeSpans":[{"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","name":"switch-test","kind":1,"startTimeUnixNano":"'"$now"'","endTimeUnixNano":"'"$((now + 1000000))"'"}]}]}]}'
  ```
  In Grafana, Explore finds `{service_name="switch-test"}` in Loki and trace
  `5b8efff798038103d269b633813fc60c` in Tempo.
- **A lost node**: watch `kubectl --context observability -n observability
  get deploy,sts -w` in one terminal and run `kubectl --context observability
  drain <node> --ignore-daemonsets --delete-emptydir-data` in another. Every
  Deployment and StatefulSet keeps at least one ready replica throughout (a
  port-forward drops when its pod is evicted; start it again). Then rerun the
  ingest calls and `kubectl --context observability uncordon <node>`.
- **The Mimir backfill, with one old block.** In `../aws/` set
  `mimirBackfill.enable = true`, plan and apply. On the host (SSM, see
  `infra/stacks/observability/README.md` "Runtime"), as root (`sudo -i`:
  Prometheus' directory is readable only by root and `prometheus`), copy one
  of Prometheus' oldest blocks (directories named by a ULID, oldest first):
  ```sh
  cd /srv/observability/prometheus/data
  ls -d 01*/ | head -3
  block=<one of them, without the slash>
  cat "$block/meta.json"                      # minTime and maxTime, in ms
  test -f "$block/meta.json" && aws s3 sync --region us-east-2 \
    "$block" "s3://macro-observability-k8s-mimir/blocks/anonymous/$block"
  ```
  Within about 15 minutes (Mimir's compactor rebuilds the bucket index), the
  `prometheus` datasource shows the host's series over that range. Leave the
  block there: the switch copies it again, and if Prometheus has compacted it
  into a larger block by then, Mimir's compactor merges the overlap. Set
  `enable` back to false and apply.

### The switch

Loki and Tempo must never run on the host and in the cluster against the same
bucket, and traffic moves last. Every step has its preview; nothing below runs
before its go-ahead. No host deploy may run between step 3 and step 8: a new
host starts Loki and Tempo again.

**Prepared beforehand, reviewed, not merged:**

- *Cluster, buckets*: `macro.backends.buckets` set to `../aws/`'s
  `host_buckets` output (`loki` = `logs`, `tempo` = `traces`), rendered.
- *Cluster, public*: `macro.grafana.localTesting = false` and
  `macro.edge.albReadinessGate = true`, rendered.
- *Cluster, notify*: `macro.grafana.notify = true`, rendered.
- *AWS layer*: `switched = true` and `mimirBackfill.enable = true` in
  `../aws/settings.nix`; its plan reviewed (two listener rules, four alarms,
  Mimir's bucket policy).

**On main already, not applied:** the observability Pulumi stack
(`infra/stacks/observability`) describes the host after the switch, and prod
runs the host from before it. Three changes are pending there:

- *Listener rule*: the stack's priority-1 rule, its target group and
  attachment, and the `observability-ui` alarm are removed. Step 5 applies
  only these, by hand, with `--target`.
- *Host role*: narrowed to GoAlert's bucket prefix. Step 8 applies it by hand.
- *Host image*: GoAlert only; the host stops running Grafana, Loki, Tempo,
  Prometheus and OTLP ingest (its own telemetry Alloy stays), and its nginx lets Grafana's GoAlert path through.
  Step 8 deploys it.

Deploy Observability refuses a plan with deletes or a role change, so it
can't replace the host before step 8, and no other host change can ship
until then. `pulumi preview` needs an AMI tagged for main's image source: a
dry run of Deploy Observability builds and tags one, then stops at its plan
check (expected while these are pending).

**On the host**, every step uses this to stop a unit and keep it stopped
(bootstrap and `observability-secrets` start them again otherwise, and NixOS
units in `/etc` take precedence over `systemctl mask --runtime`):

```sh
hold() {
  for unit in "$@"; do
    sudo mkdir -p "/run/systemd/system/$unit.service.d"
    printf '[Unit]\nConditionPathExists=/run/observability-switch-never\n' |
      sudo tee "/run/systemd/system/$unit.service.d/switch-hold.conf" >/dev/null
  done
  sudo systemctl daemon-reload
  sudo systemctl stop "$@"
  systemctl show -p Id -p ActiveState "$@"    # every one: ActiveState=inactive
}
release() {
  for unit in "$@"; do sudo rm -f "/run/systemd/system/$unit.service.d/switch-hold.conf"; done
  sudo systemctl daemon-reload
  sudo systemctl start "$@"
}
```

**Before step 3**, while nothing has stopped yet: run Deploy Observability
on main as a dry run, which tags main's AMI (it then stops at its plan check,
as expected), and run step 5's `pulumi preview`. It must list exactly the four
deletes; anything else, stop here.

**Steps:**

1. **Apply the AWS layer** and wait for healthy targets (`../aws/README.md`
   "The switch"). No traffic moves yet.
2. **Merge *Cluster, public***. Sync `observability-namespace` first, so the
   new edge pods get the readiness gate, then `edge` and `grafana`:
   ```sh
   argocd app sync argocd/observability-namespace
   argocd app sync argocd/edge argocd/grafana
   argocd app wait argocd/edge argocd/grafana --sync --health --timeout 900
   kubectl --context observability -n observability get pods -l app.kubernetes.io/name=edge \
     -o jsonpath='{range .items[*]}{.metadata.name} {.spec.readinessGates[*].conditionType}{"\n"}{end}'
   ```
   Every edge pod lists a `target-health.elbv2.k8s.aws/...` gate and is
   ready, which means the ALB sees it healthy. Grafana now expects
   `grafana.macro-internal.com`, which still reaches the host; its
   notifications stay muted.
3. **Baseline, then stop the host's Loki and Tempo.** First note what reaches
   the host, to compare in step 6:
   ```sh
   curl -fsS http://127.0.0.1:9090/api/v1/query --data-urlencode 'query=count by (job) ({__name__=~".+"})'
   curl -fsS http://127.0.0.1:3100/loki/api/v1/query --data-urlencode 'query=sum by (service_name) (count_over_time({service_name=~".+"}[10m]))'
   ```
   Then flush and stop. Loki's endpoint returns once its chunks are in S3;
   Tempo's answers at once and flushes in the background, so wait for its log
   line:
   ```sh
   since=$(date '+%F %T')
   curl -fsS -X POST 'http://127.0.0.1:3100/ingester/shutdown?flush=true&terminate=false'
   curl -fsS -X POST http://127.0.0.1:3200/shutdown
   timeout 900 sh -c "until sudo journalctl -u tempo --since '$since' | grep -q 'shutdown handler complete'; do sleep 5; done" \
     && hold loki tempo
   ```
   If the wait times out, stop here and read `sudo journalctl -u tempo`. Logs and
   traces sent from now until step 5 is done are lost: the time steps 4 and 5
   take.
4. **Merge *Cluster, buckets*** and sync `loki` and `tempo` at that commit,
   then wait until every pod has rolled and check they run with the host's
   buckets:
   ```sh
   merge=<the merge commit on main>
   argocd app get argocd/loki --hard-refresh >/dev/null; argocd app get argocd/tempo --hard-refresh >/dev/null
   argocd app sync argocd/loki argocd/tempo --revision "$merge"
   argocd app wait argocd/loki argocd/tempo --operation --health --timeout 1800
   for app in loki tempo; do argocd app get argocd/$app -o json |
     jq -r '[.metadata.name, .status.operationState.phase, .status.operationState.syncResult.revision] | join(" ")'; done
   # both: Succeeded $merge. Anything else, or a bucket below that isn't the host's: stop.
   kubectl --context observability -n observability get configmap loki -o yaml | grep bucketnames
   kubectl --context observability -n observability get configmap tempo-config -o yaml | grep 'bucket:'
   for w in statefulset/loki statefulset/tempo-ingester statefulset/tempo-metrics-generator \
     deployment/tempo-compactor deployment/tempo-querier deployment/tempo-query-frontend \
     deployment/tempo-distributor deployment/tempo-memcached; do
     kubectl --context observability -n observability rollout status "$w"
   done
   ```
   Check the history is there, a week back:
   ```sh
   kubectl --context observability -n observability port-forward svc/loki 3100 &
   kubectl --context observability -n observability port-forward svc/tempo-query-frontend 3200 &
   week=$(date -d '7 days ago' +%s)
   curl -fsS -G http://localhost:3100/loki/api/v1/query --data-urlencode time=$week \
     --data-urlencode 'query=sum by (service_name) (count_over_time({service_name=~".+"}[1h]))'
   curl -fsS -G http://localhost:3200/api/search --data-urlencode start=$week \
     --data-urlencode end=$((week + 3600)) --data-urlencode limit=5
   ```
   Both list services and traces. Empty means the buckets are wrong: go back.
5. **Move the traffic.** From `infra/stacks/observability` on main, apply
   only the *listener rule* deletions (a dry run of Deploy Observability must
   have tagged main's AMI first):
   ```sh
   p=urn:pulumi:prod::observability
   targets=(--target "$p::aws:lb/listenerRule:ListenerRule::observability-hosts"
     --target "$p::aws:lb/targetGroupAttachment:TargetGroupAttachment::observability"
     --target "$p::aws:lb/targetGroup:TargetGroup::observability"
     --target "$p::aws:cloudwatch/metricAlarm:MetricAlarm::observability-ui")
   pulumi preview --stack macro-inc/observability/prod --diff "${targets[@]}"   # exactly four deletes
   pulumi up --stack macro-inc/observability/prod --diff "${targets[@]}"
   ```
   The ALB now sends `grafana.` and `otlp.macro-internal.com` here. At once,
   on the host, `hold grafana`: its rules now see no new data and would page.
6. **Check, then let this Grafana notify.** Sign in at
   https://grafana.macro-internal.com. After about 10 minutes, Explore on
   `prometheus` and `loki` runs the two baseline queries of step 3: the jobs
   and services that send to `otlp.` are there with fresh samples (the host's
   own scrape jobs aren't; the cluster scrapes itself). Then the `Prod alerts`
   dashboard shows rules with data and nothing firing that wasn't firing
   before. Merge *Cluster, notify* and sync `grafana`. Between step 5 and here
   no Grafana notifies; CloudWatch alarms still do. Until step 8 its GoAlert
   contact points still fail (the old host's nginx answers 404 on their path),
   so a prod Grafana alert pages nobody: only CloudWatch alarms (through SNS)
   and the watchdog still alert (Grafana's SNS route is for dev alerts). From step 5 until
   step 8's contact point check passes, someone watches the cluster Grafana's
   firing alerts (Alerting, Alert rules) and pages by hand; run steps 7 and 8
   back to back.
7. **Copy the metrics history into Mimir.** On the host, start `sudo bash -euo
   pipefail` (any failing command then ends it before the next runs), paste
   `hold`, and take a snapshot with Prometheus' own binary (the service has no
   admin API), check it, then copy it:
   ```sh
   prom=$(systemctl show -p ExecStart --value prometheus | grep -o '/nix/store/[^ ]*/bin/prometheus' | head -1)
   test -x "$prom"
   data=/srv/observability/prometheus/data
   hold prometheus
   printf 'global: {}\n' > /run/snapshot-prometheus.yml
   sudo -u prometheus "$prom" --config.file=/run/snapshot-prometheus.yml \
     --storage.tsdb.path="$data" --storage.tsdb.retention.time=1y \
     --web.listen-address=127.0.0.1:9091 --web.enable-admin-api >/run/snapshot-prometheus.log 2>&1 &
   timeout 900 sh -c 'until curl -fsS http://127.0.0.1:9091/-/ready; do sleep 5; done' # WAL replay
   name=$(curl -fsS -X POST http://127.0.0.1:9091/api/v1/admin/tsdb/snapshot | grep -o '"name":"[^"]*"' | cut -d'"' -f4)
   pkill -f -- '--web.listen-address=127.0.0.1:9091'
   echo "snapshot: ${name:?no snapshot}"
   ls "$data/snapshots/$name"                  # block directories, 01...
   aws s3 sync --region us-east-2 "$data/snapshots/$name/" s3://macro-observability-k8s-mimir/blocks/anonymous/
   ```
   If the readiness wait times out, read `/run/snapshot-prometheus.log`. About
   15 minutes after the copy Grafana shows the host's 30 days of metrics,
   except its last 12 hours, which Mimir reads from blocks only once they are
   12 hours old (`query_store_after`). Then set `mimirBackfill.enable = false`
   in `../aws/` and apply.
8. **Deploy the GoAlert-only host**: follow "The GoAlert-only rollout" in
   `infra/stacks/observability/README.md`: its checks, a dry run of Deploy
   Observability, a targeted `pulumi up` of the narrowed host role (the deploy
   workflow refuses role changes), then the real run. It replaces the host,
   which also drops every `hold`.
9. **Afterwards**: remove the localhost redirect URI from the Google OAuth
   client, and set `macro.cluster.autoSync = true`.

### Going back

The cluster's Loki and Tempo leave the host's buckets before the host's run
again, every time:

1. Revert *Cluster, buckets*, and *Cluster, notify* if merged, in one change.
   With auto-sync on (step 9), first merge a separate change that sets
   `macro.cluster.autoSync = false`, wait until `apps` has applied it (every
   Application's `spec.syncPolicy` has no `automated`), and only then merge
   the revert: in one change the children could sync it before their policy
   is off, and a pinned `--revision` sync is refused while auto-sync is on. Sync `grafana` at the revert's commit and
   wait until no pod of the old ReplicaSet is left, not even terminating, so
   no Grafana that notifies is running when the host's starts:
   ```sh
   argocd app wait argocd/grafana --operation --health
   k="kubectl --context observability -n observability"
   hash=$($k get deployment grafana -o jsonpath='{.metadata.annotations.deployment\.kubernetes\.io/revision}')
   rs=$($k get rs -l app.kubernetes.io/name=grafana -o json |
     jq -r --arg rev "$hash" '.items[] | select(.metadata.annotations["deployment.kubernetes.io/revision"] == $rev) | .metadata.labels["pod-template-hash"]')
   if [ -n "$rs" ] && [ "$(printf '%s\n' "$rs" | wc -l)" -eq 1 ]; then
     until pods=$($k get pods -l "app.kubernetes.io/name=grafana,pod-template-hash!=$rs" -o name) && [ -z "$pods" ]; do sleep 5; done; echo "old Grafana pods gone"
   else echo "STOP: not one current ReplicaSet: $rs"; fi
   ```
   Then sync `loki` and `tempo` at the same commit and wait and check as in
   step 4: the buckets are `macro-observability-k8s-loki` and
   `macro-observability-k8s-tempo` again. Then check no pod of the old
   revision is left, not even terminating: `kubectl --context observability
   -n observability get pods -l 'app.kubernetes.io/name in (loki,tempo)'`
   shows only pods younger than the sync.
2. **If step 8 narrowed the host role but didn't replace the host**, widen
   the role again first: the targeted `pulumi up` of `observability-storage`
   (`infra/stacks/observability/README.md`, "Deploying") from a checkout with
   the full host's role and a tagged AMI, such as the commit the running host
   was built from, so the held services have their permissions when released.
   Then go on as "Otherwise" below.
   **If step 8 deleted the old host** (whether or not its replacement came up),
   put the full host back on main (the *host
   image* and *host role* parts of `infra/stacks/observability` as they were before the
   switch) and deploy it as "Going back to the full host" in
   `infra/stacks/observability/README.md` says: widen the role with the
   targeted `pulumi up`, then Deploy Observability, dry run first. The new
   host starts all its services.
   **Otherwise** (the original host still runs), on it: `release loki tempo grafana prometheus` (the
   ones held so far).
3. **If step 5 ran**, put the *listener rule*, target group, attachment and
   alarm back in `infra/stacks/observability/index.ts` on main, then preview
   and apply them by hand with the same `--target`s as step 5, so the ALB
   sends both names to the host again. Revert *Cluster, public* if Grafana
   should be tested at localhost again.

Logs, traces and metrics written to the cluster in the meantime stay there:
metrics in Mimir's own bucket, and logs and traces in the host's buckets but
with the cluster's index, which the host's Loki and Tempo may not list.

## Forgejo

`modules/forgejo.nix`; the runners and KEDA are separate applications.

```
ALB ── git.macro-internal.com, obs-k8s-forgejo ──────────▶ forgejo-http:3000 ──▶ forgejo ─┬─ RDS observability-forgejo (TLS, verify-full)
tailnet ── ssh.git.macro-internal.com:22 (forgejo-ssh) ──▶ proxy (tailscale) ▶ forgejo-ssh:22 → 2222 ─┘ ├─ S3 macro-forgejo (Pod Identity)
runners (forgejo-runners), KEDA (keda) ──────────────────▶ forgejo-http:3000              └─ /data: 50 GiB gp3 (repositories, host keys, queue, indexes)
```

- **The image** is Macro's fork of Forgejo, github.com/macro-inc/forgejo
  (branch `macro`: upstream's release tag plus the Macro theme, logo and
  sign-in page; its `MACRO.md` says how to rebase onto a new release). Its
  CI pushes a multi-arch rootless image to the ECR repository `forgejo` in
  this account (`../aws/`), which the nodes pull with their own role.
  `macro.forgejo.image` pins the tag (without `-rootless`, which the chart
  appends) and the index digest. To release a fork change: merge it into
  `macro`, take the digest from the workflow run's summary, set `tag` and
  `digest`, render, sync. To roll back, set the previous `tag` and
  `digest` (`git log -p modules/forgejo.nix`) and sync; stock Forgejo is
  registry `code.forgejo.org`, repository `forgejo/forgejo`, tag `17.0.2`,
  digest `sha256:39362ab93a94c0c9b8b330d2a877ddbb3f02fa8c0cba1b8d686d437b39f36a04`
  (then also set `APP_NAME` back to `Forgejo` if wanted). The same database
  and volume work with either image.
- **Synced by hand**: the `forgejo` application has auto-sync off whatever
  `macro.cluster.autoSync` says, so a merge shows its diff and changes nothing
  until someone runs `argocd app sync argocd/forgejo`. A change can be run
  from its branch before it merges: point the application at the branch
  (`kubectl -n argocd patch application forgejo --type merge -p
  '{"spec":{"source":{"repoURL":"git@github.com:macro-inc/macro-internal.git","targetRevision":"<branch>"}}}'`)
  and sync it. Until the merge, don't sync `apps` (it would point `forgejo`
  back at `main`). Right after the merge, which deletes the branch, point it
  back at `main` the same way and check that it shows Synced with no diff.
- **One replica**, replaced rather than rolled (`Recreate`; its volume is
  `ReadWriteOnce` in one zone), only in the ALB's zones, with the load
  balancer controller's readiness gate. A restart is about a minute of
  downtime: a release, a config change, the yearly password rotation
  (Reloader, as Grafana's) or a new metrics token.
- **Storage.** Repositories, the built-in queue and the issue indexer are on
  the volume `forgejo-data`, the only volume in the namespace (`../aws/`'s
  AWS Backup plan takes every EBS volume tagged with namespace `forgejo`);
  Argo CD never prunes it. LFS, attachments, avatars, packages and Actions
  logs and artifacts go to `macro-forgejo` through Forgejo's S3 client with
  no access key: minio-go's IAM provider (v7.1.0 in Forgejo 17.0.2) reads
  Pod Identity's `AWS_CONTAINER_CREDENTIALS_FULL_URI` and
  `AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE`. Sessions are in the database.
- **Sign-in** is Google only, for macro.com accounts: the chart creates or
  updates the OAuth source `Google` at every start (`gitea.oauth`, required
  claim `hd = macro.com`), and an account is made at its first sign-in
  (username: the email's local part). Its OAuth client is `forgejo/google-oauth`;
  its authorized redirect URI is
  `https://git.macro-internal.com/user/oauth2/Google/callback`. Passwords
  work nowhere: password sign-in is off in the web UI
  (`ENABLE_INTERNAL_SIGNIN = false`) and as HTTP basic auth
  (`ENABLE_BASIC_AUTHENTICATION = false`). Git and the API take access
  tokens and SSH keys ("Using Forgejo" below).
- **Git over SSH** goes over a tailnet ("Tailscale"):
  `ssh.git.macro-internal.com` resolves to the tailnet address of the node
  `forgejo-ssh`, the Tailscale operator's proxy for the Service
  `forgejo-ssh`, port 22 to Forgejo's built-in SSH server on 2222. Keys only,
  the ones users add in their settings. The host key (RSA,
  `/data/ssh/gitea.rsa`) is generated once on the volume and survives
  restarts. The pod sees the proxy's address, not the client's. Until the
  cut-over, the old internet-facing Network Load Balancer (`../aws/`
  `modules/forgejo-ssh.nix`, open only to the agent host, the
  TargetGroupBinding `forgejo-ssh`) still reaches it too.
- **Break-glass admin** `forgejo-admin`, password `forgejo/admin-password`,
  reset to that at every start. The password signs in nowhere; use the CLI
  in the pod (`kubectl --context observability -n forgejo exec deploy/forgejo
  -c forgejo -- forgejo admin user list`), and for the API a token it makes
  (`forgejo admin user generate-access-token --username forgejo-admin
  --token-name <name> --scopes <scopes> --raw`; delete it in the user's
  tokens when done), e.g. to make a Google account admin
  (`PATCH /api/v1/admin/users/<name>` with `{"admin": true}`) or with
  `forgejo admin user create --admin`.
- **Secrets** (Secrets Manager, filled by hand; `../aws/` creates them
  empty). `secret-key`, `internal-token`, `jwt-secret` and `lfs-jwt-secret`
  are written into `app.ini` on the volume at the first start and kept from
  then on: changing them later does nothing, and a changed `secret-key`
  would make the secrets Forgejo stored unreadable. The database password,
  the metrics token, the OAuth client and the admin password are read at
  every start.

  | Secret | Value |
  | --- | --- |
  | `forgejo/secret-key`, `forgejo/internal-token`, `forgejo/jwt-secret`, `forgejo/lfs-jwt-secret` | `forgejo generate secret SECRET_KEY` (`INTERNAL_TOKEN`, `JWT_SECRET`, `LFS_JWT_SECRET`), e.g. `docker run --rm code.forgejo.org/forgejo/forgejo:17.0.2-rootless forgejo generate secret SECRET_KEY` |
  | `forgejo/google-oauth` | `{"client_id": "...", "client_secret": "..."}` of a Google OAuth web client |
  | `forgejo/admin-password` | a long random password |
  | `forgejo/metrics-token` | a random token (`openssl rand -hex 32`) |
  | `forgejo/runner-secret`, `forgejo/keda-token` | the runners' (see their module) |
- **Network.** Forgejo takes port 3000 from the ALB's subnets, the
  `forgejo-runners` namespace, KEDA's operator and the node Alloy, and SSH
  (2222) from its tailnet proxy and the ALB's subnets, where the SSH load
  balancer is too; nothing
  else; it reaches its database, HTTPS anywhere (Google, S3, mirrors,
  webhooks) and the Pod Identity agent. Pod Security `restricted`.
- **Monitoring.** The node Alloy scrapes `/metrics` with the metrics token
  (`job="forgejo/forgejo"`; a copy of the token is the Secret
  `forgejo-metrics-token` in `alloy`) and KEDA's operator
  (`job="keda/keda-operator"`). Grafana's `Forgejo` rule group (folder
  Macro, GoAlert notify): Forgejo down (no successful scrape for 5 minutes),
  the repository volume over 80% for 15 minutes (kubelet volume stats), Actions
  jobs waiting (KEDA's count of waiting and running jobs above the runner
  containers running, for 10 minutes: Forgejo exports no Actions metrics, so
  a queue that never empties stands in for a job waiting 10 minutes) and
  KEDA failing to read the queue, and the SSH tailnet proxy not running for 5
  minutes. The ALB's
  health check of `/api/healthz` (which checks the database too) has its own
  CloudWatch alarms in `../aws/`.

### Bringing Forgejo up

1. **Apply `../aws/`** (its README), so the database, bucket, secrets,
   target group and DNS exist.
2. **Fill the secrets** in the table above (`aws secretsmanager
   put-secret-value --region us-east-2 --secret-id forgejo/<name>
   --secret-string ...`), except `forgejo/keda-token`. Register
   `https://git.macro-internal.com/user/oauth2/Google/callback` on the Google
   OAuth client.
3. **Create the namespace**: `argocd app sync argocd/forgejo` ("Bootstrap"
   has the CLI). The `forgejo` application never syncs by itself, even with
   `autoSync` on; at this point it makes the namespace, its policies and a
   Deployment at 0 replicas.
4. **Set the database**: `macro.forgejo.database = { host = "<forgejo_db_address>";
   secretArn = "<forgejo_db_secret_arn>"; }` in `env/prod.nix` (`nix run
   .#tofu -- main output` in `../aws/`), render and merge. That deploys
   Reloader's Role in `forgejo`, the node Alloy's scrape and the alert
   rules; sync `forgejo` again at once (its ExternalSecrets, the volume, the
   TargetGroupBinding and one replica), or `Forgejo down` fires after 5
   minutes.
5. **Check**: `kubectl --context observability -n forgejo get pods` is
   ready (the readiness gate means the ALB sees it healthy), and
   `kubectl ... logs deploy/forgejo -c configure-gitea` shows the admin and
   the `Google` source configured. Open https://git.macro-internal.com and
   sign in with Google; a non-macro.com account is refused.
6. **Make admins**: with the break-glass admin, give the first Google
   accounts admin rights (above).
7. **KEDA's token**: as an admin, create an access token that can read the
   `macro` organization's pending Actions jobs (the scope the runners'
   module names), put it in `forgejo/keda-token`, and KEDA picks it up at
   the ExternalSecret's next refresh.

### Using Forgejo

Sign in at https://git.macro-internal.com with Google first: that makes the
account. Then, under **Settings**:

- **SSH keys** (Settings > SSH / GPG keys > Add key): paste a public key. In
  `~/.ssh/config`:
  ```
  Host ssh.git.macro-internal.com
    User git
    IdentityFile ~/.ssh/<your key>
    IdentitiesOnly yes
  ```
  The SSH user is always `git` (set above). `ssh -T
  ssh.git.macro-internal.com` answers "successfully authenticated"; clone
  with `git clone ssh.git.macro-internal.com:<owner>/<repo>.git`, or the
  `ssh://` URL the repository page shows, which is the same.
- **Access tokens** (Settings > Applications > Generate new token): pick
  only the scopes the tool needs: `read:repository` to clone,
  `write:repository` to push; creating a repository also needs
  `write:user` (your own) or `write:organization` (an organization's). A
  token with too little scope gets 403.
  - **Git over HTTPS**: the token is the password (any username), e.g. a
    credential helper, or once `git -c credential.helper=store clone
    https://git.macro-internal.com/<owner>/<repo>.git`.
  - **API**: `curl -H "Authorization: token $FORGEJO_TOKEN"` (or
    `Authorization: Bearer`) `https://git.macro-internal.com/api/v1/...`;
    reference at https://git.macro-internal.com/api/swagger. Gitea-compatible
    SDKs and CLIs work too: `fj` (`fj -H git.macro-internal.com auth
    add-token`, then paste the token) and `tea` (`tea login add --name macro
    --url https://git.macro-internal.com --token $FORGEJO_TOKEN`).
- **OAuth2 applications** (Settings > Applications > Manage OAuth2
  applications): for an SDK or tool that signs users in instead of using a
  personal token. Forgejo is the provider; `/login/oauth/authorize` and
  `/login/oauth/access_token`, with PKCE for public clients.

### Mirroring a repository to GitHub

A Forgejo push mirror keeps a read-only GitHub copy of a repository whose
source of truth is here (`macro/connect` -> `macro-inc/connect`, all
branches and tags, on every push and hourly). It lives in Forgejo's
database and GitHub's settings, not in this repository; set it up by hand:

1. On GitHub, lock the repository:
   - Disable Actions (`gh api -X PUT repos/<org>/<repo>/actions/permissions
     -F enabled=false`) so mirrored pushes run no workflows, and turn off
     Issues, Wiki and Projects (`gh api -X PATCH repos/<org>/<repo> -F
     has_issues=false -F has_wiki=false -F has_projects=false`). Say in the
     description that it is a mirror and where to push.
   - Two rulesets, one for branches and one for tags, on `~ALL` refs:
     restrict creation, update, deletion and non-fast-forward, with the
     deploy key (`actor_type: DeployKey`) as the only bypass actor. The
     bypass covers every write deploy key: keep the mirror's key the
     repository's only one.
   - No classic branch protection: a deploy key can't be on its push
     allowances, so it refuses the mirror's force-pushes and deletions
     (GH006), whatever the rulesets allow.
   - Disable Dependabot security updates: the mirrored `dependabot.yml`
     would have it open branches the rulesets refuse.
   - Turn off secret scanning push protection (secret scanning alerts
     stay on). Its bypass belongs to the user who pushed, and a deploy key
     has none, so a test value that looks like a token (the connector's
     recorded canaries) would block the mirror for good. Resolve such
     alerts as `used_in_tests` so a real one stands out.
2. On Forgejo, as a repository admin: `POST
   /api/v1/repos/<owner>/<repo>/push_mirrors` with `{"remote_address":
   "ssh://ssh.github.com:443/<org>/<repo>.git", "use_ssh": true,
   "sync_on_commit": true, "interval": "1h0m0s"}`. Forgejo makes the key
   pair, keeps the private key, and returns `public_key`. No user in the
   address: SSH uses the Forgejo process's user, `git`, which is GitHub's
   (`remote_username` is refused together with `use_ssh`). Use
   `ssh.github.com:443`: Forgejo's NetworkPolicy lets it out only on 443,
   so `github.com:22` times out.
3. On GitHub: add that public key as the repository's deploy key with
   write access (`gh api -X POST repos/<org>/<repo>/keys -f title=... -f
   key=... -F read_only=false`). It reaches only that repository.
4. Push anything to the Forgejo repository (or delete a branch):
   `sync_on_commit` queues a sync in the background. Don't use `POST
   .../push_mirrors-sync` for the first one: it runs inside the request
   and the ALB cuts it off at 60 s. `GET .../push_mirrors` shows
   `last_update` and `last_error`; Forgejo's log (`mirror_push.go`) has
   the rest.
5. Check: `git ls-remote` of both sides lists the same branches and tags,
   and a person's push or branch deletion on GitHub is refused (GH013),
   while a branch or tag deleted on Forgejo disappears from GitHub with
   the next sync.

## Tailscale

`modules/tailscale.nix`, the `tailscale` application: the Tailscale
Kubernetes operator (chart `tailscale-operator`, pinned images), which joins
the tailnet `macro.tailscale.tailnet` as `observability-k8s-operator`
(`tag:k8s-operator`) with the OAuth client in the Secrets Manager secret
`macro.tailscale.oauthSecret` (ExternalSecret `operator-oauth`; `../aws/`
README "Tailnet" makes it and says what goes in it, and what the tailnet's
policy must allow). It puts on the tailnet every Service annotated
`tailscale.com/expose`, today only Forgejo's `forgejo-ssh`: a proxy
StatefulSet `ts-forgejo-ssh-*` here, node `forgejo-ssh`, tag `tag:forgejo`
(`macro.forgejo.ssh.tailnet`), port 22 to the Service.

- **Address.** The proxy keeps its node key in a Secret here, so its
  tailnet address survives restarts; `../aws/` points
  `ssh.git.macro-internal.com` at it (`forgejo.ssh.tailnetAddress`). A
  proxy made anew (its Service unannotated, or that Secret deleted) gets a
  new address, to set there.
- **Pod Security `privileged`.** A proxy runs a privileged init container
  that turns on IP forwarding and is privileged itself (iptables). The
  namespace holds nothing but the operator and its proxies.
- **Network.** Nothing comes in (peers reach the proxy over WireGuard
  sessions it opens, or DERP relays). Out: DNS, HTTPS anywhere (the API
  server, Tailscale's control plane, DERP), HTTP and UDP to the internet
  (STUN, WireGuard), and each proxy to the pods behind its Service
  (`macro.tailscale.egress`; Forgejo's on 22 and 2222). Forgejo admits SSH
  from its proxy's pods (`macro.tailscale.proxyPeer`): the proxy
  masquerades, so the client's tailnet address never reaches Forgejo.
- **Bringing it up.** Fill the secret, `argocd app sync argocd/tailscale`,
  wait for the operator's node in the tailnet's admin console, then
  `argocd app sync argocd/forgejo` (the Service annotation): the operator
  makes the proxy, and `forgejo-ssh` joins. `kubectl --context observability
  -n tailscale logs deploy/operator` says why a proxy can't join (usually
  the policy: `tag:forgejo` must be owned by `tag:k8s-operator`). Once SSH
  works over the tailnet, set `macro.forgejo.ssh.tailnet.enable = true` in
  `env/prod.nix` (render, merge; `grafana` auto-syncs) with the change that
  sets `tailnetAddress` in `../aws/`: it adds the "Forgejo SSH tailnet proxy
  down" alert, which would fire all the time while the proxy doesn't exist.

## Why it's built this way

- **Rendered YAML is committed.** Argo CD needs no Nix, and a reviewer sees
  exactly what changes on the cluster. CI fails when it is stale.
- **cert-manager for the load balancer controller's webhook.** The chart
  otherwise generates a new CA on every render, so the committed YAML would
  never match a fresh render.
- **CRD schemas without descriptions or examples.** They mean nothing to the
  API server and made up most of the YAML.
- **Alloy in its own namespace.** It mounts host paths, which the
  `observability` namespace's Pod Security level (baseline) forbids. It
  mounts only `/proc`, `/sys` and `/var/log` read-only, plus its own data
  directory: with the node's whole root it could read every pod's service
  account token, so the filesystem collector is off.
- **Grafana's provisioning in its own ConfigMaps, not chart values.** The
  chart runs datasource and alerting values through Helm's `tpl`, which
  would evaluate the alert annotations' own Go templates.
- **The edge answers the ALB's health check itself.** A Grafana outage then
  shows as 5xx on the target group instead of taking the OTLP host down with
  it, since both hosts share the edge.
- **Grafana's plugins come from grafana.com at startup** (`preinstall_sync`,
  pinned versions, no auto-update): the image has none, and the host's come
  from nixpkgs.

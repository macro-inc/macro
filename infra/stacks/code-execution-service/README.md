# code-execution-service

The hosts that run every code-mode program (`ExecuteCode`, routines, public
MCP) for the agent harness, each in a single-use bubblewrap sandbox. The
service is `services/code_execution_service`; how it sandboxes is in
`docs/architecture/code-execution.md`.

## What this stack makes

| Resource | Why |
| --- | --- |
| ECR repository + image (`docker/Dockerfile`, `SERVICE_NAME=code_execution_service`) | The service, `code_sandbox_init`, Deno, bubblewrap and the entrypoint |
| Auto Scaling group of EC2 instances (`host.ts`) | Plain Docker on Amazon Linux 2023, not ECS (below) |
| Launch template | IMDSv2 only with a hop limit of 1, encrypted gp3 root, user data from `user_data.ts` |
| Internal NLB `code-execution-rpc[.dev].internal.macro.com:8449` | `InternalRpcLoadBalancer` with instance targets, health-checked on `GET /health` (8080) |
| Host security group | In: the NLB only, on 8449 and 8080. Out: 443/80 anywhere, 53 to the VPC resolver. No SSH |
| Instance role | ECR pull of this repository, `CreateLogStream`/`PutLogEvents` on its log group, `GetSecretValue` on its Doppler sync secret and the ingest-only telemetry token. Nothing else: no SSM, S3 or KMS |
| Log group `/macro/code-execution-service/<stack>` | 30 days; one stream per instance, plus `<instance>-alloy` |
| Alarm `code-execution-service-healthy-hosts-<stack>` | Fewer healthy hosts than `desired` for 5 minutes |

Only the agent harness's security group may reach the NLB, and the service
admits only the harness's SPIFFE identity (`code_execution_rpc` `caller.rs`).

## Why EC2 and not Fargate or ECS

- Fargate can't create user namespaces: no privileged mode, only `SYS_PTRACE`
  can be added, and `dockerSecurityOptions` is refused
  ([Fargate security](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/fargate-security-considerations.html)).
- ECS on EC2 allows no seccomp option and no cgroup namespace setting
  ([ContainerDefinition](https://docs.aws.amazon.com/AmazonECS/latest/APIReference/API_ContainerDefinition.html)),
  so it would need a privileged task anyway, plus the ECS agent's role.
- Plain Docker gives `--privileged --cgroupns=private`: the container's
  entrypoint delegates a cgroup subtree (the way systemd's `Delegate=yes`
  does), makes the kernel's knobs read-only and drops to uid 10001 with only
  `CAP_SETUID` and `CAP_SETGID` under dumb-init
  (`docker/code_execution_service/entrypoint.sh`). The container's root is
  read-only (`--read-only`, tmpfs `/run` and `/tmp`). The local stack runs
  the same image and entrypoint.

## What user data does

`user_data.ts` renders it (snapshot in `__snapshots__/`):

1. Logs `/sys/kernel/security/lsm` and `user.max_user_namespaces`.
2. Installs Docker and iptables.
3. Installs the `code-execution-firewall` unit (before Docker, every boot):
   no non-root uid reaches 169.254.169.254, and the sandbox uids
   (200000-200063) send nothing at all.
4. Runs the service container (digest-pinned) with `APP_SECRETS_JSON` from
   the Doppler sync secret.
5. Starts Alloy on 127.0.0.1:4317 (`host-telemetry.alloy`), exporting to
   Grafana with the ingest-only token, in the background (the transient
   unit `code-execution-alloy`), so a Docker Hub outage delays telemetry,
   not the host's health. No Datadog key on these hosts: in Datadog the
   harness's trace ends at its RPC client span; the service's spans are in
   Grafana Tempo.

User data holds no secrets. Every image is a new digest in user data, so a new
launch template version, which starts a rolling instance refresh: new hosts
come up healthy before old ones go, and a failed refresh rolls back.

## Config

| Key | dev | prod |
| --- | --- | --- |
| `amiId` | pinned AL2023 kernel 6.12 x86_64 | same |
| `instanceType` | `c7i.xlarge` | `c7i.2xlarge` |
| `desired` | 1 | 2 (the group may double it during a refresh) |

The service's Doppler project (`code-execution-service`, `dev` and `prd`)
holds only its internal RPC leaf (`INTERNAL_RPC_CERTIFICATE`,
`INTERNAL_RPC_PRIVATE_KEY`, `INTERNAL_RPC_CA_BUNDLE`), written by the
`internal-pki` stack. The SDK hosts it checks runs against (`EndpointGuard`)
are typed service URLs, the documents CDN included
(`DocumentContentPublicUrl`), computed the same way as in the harness, so
nothing is copied between projects.

## First deploy

Nothing is done by hand. Merging deploys it to dev and a release to prod,
through `deploy_all_services.yml`:

1. "Apply platform stacks" runs `pulumi up` on `doppler-projects` (creates
   this project, its `dev`/`prd` configs and their Secrets Manager sync to
   `/doppler-sync/code-execution-service/<stack>`) and `internal-pki` for the
   environment (issues this service's leaf and writes it to the config). The
   deploy's principal may sign with the CA key (`signingPrincipalArns`). The
   step refuses a plan that would delete or replace anything.
2. `deploy-early-services` deploys this stack before any service that lists it in
   `deploy_after` (`.github/services-config.json`: the agent harness). Its
   `pulumi up` returns only once `desired` hosts pass the NLB health check,
   which is the service's self-test (`waitForElbCapacity`).
3. The harness, and every other service, deploy only if that stage
   succeeded. A failed or unhealthy first deploy of this service stops the
   harness from moving code mode onto it; the run fails and Dev's deploy
   alert fires.

After the first deploy, a new image rolls the hosts (instance refresh,
100% healthy minimum), so the harness always has healthy hosts to call.

`code_execution_service_doppler_config` (the `doppler-config` CI check)
checks the live configs once they exist; before the first deploy it checks
that `doppler-projects` and `internal-pki` declare the project and the
certificate and that the service's `Config` needs no other value.

A manual "Deploy Service (Generic)" of the harness alone skips this order:
deploy this service first.

Landlock: the pinned AMI's release (2023.12.20261209) ships kernel6.12
6.12.120-145.218, built with `CONFIG_SECURITY_LANDLOCK=y` and
`CONFIG_LSM="landlock,lockdown,yama,..."` (read from that package's
`/lib/modules/<version>/config` in the AL2023 repository), so Landlock is
active with no boot parameter unless `lsm=` overrides the list. After an
AMI bump, check the new kernel's config the same way.

On the first dev boot, check the instance's log stream for
`user.max_user_namespaces` > 0 and `landlock` in the LSM list; the service's
self-test refuses to report healthy without user namespaces or with a
Landlock ABI below 6.

## Operating

- No shell access (no SSM, no SSH). Diagnose from the log group and traces;
  replace a host by terminating it or starting an instance refresh.
- Secrets are read at first boot. After changing a Doppler value, start an
  instance refresh.

### Updating the AMI

```sh
aws ssm get-parameter --name /aws/service/ami-amazon-linux-latest/al2023-ami-kernel-6.12-x86_64 \
  --query Parameter.Value --output text
```

Put the ID (and its name, from `aws ec2 describe-images`) in both
`Pulumi.<stack>.yaml` files. The deploy rolls the hosts.

## Checks

From `infra/`: `bun run check` (runs `test:code-execution`) and Biome.

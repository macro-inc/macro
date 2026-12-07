# connector-service stack

The connector service (`services/connector_service`) in its own VPC in the main account.
`dev` and `prod` are two stacks of this one program; they differ only in the values in
`Pulumi.<stack>.yaml`.

## Layout

| File | What |
| --- | --- |
| `index.ts` | Wiring and stack outputs |
| `settings.ts` | The stack config (the only per-stack data) |
| `constants.ts` | Sizes, counts, ports, retention: the same in every stack |
| `network.ts` | VPC `connector-<stack>`: 2 zones, public and private subnets, a NAT gateway and Elastic IP per zone, AWS endpoints |
| `private-api.ts` | Internal NLB (TLS) → port 8080, the PrivateLink endpoint service, its consumer endpoint in the shared VPC, the private hostname |
| `public-edge.ts` | Internet-facing ALB → port 8081 for the hosted pages only, its certificate, WAF |
| `service.ts` | Fargate service, the migration task, autoscaling, alarms, the audit log route |
| `iam.ts`, `keys.ts`, `database.ts`, `secrets.ts`, `audit.ts`, `events.ts`, `backup.ts`, `doppler.ts` | Roles, KMS keys, RDS, provider secrets, the audit log group, key alerts, backups, Doppler config |

## Stack config

| Key | dev | prod |
| --- | --- | --- |
| `connector-service:vpcCidr` | `10.42.0.0/16` | `10.43.0.0/16` |
| `connector-service:publicHostnames` | `[connector.dev.macro.com]` | `[connector.macro.com]` |
| `connector-service:privateHostname` | `connector.dev.macro-internal.com` | `connector.macro-internal.com` |
| `connector-service:tokenIssuer` | `authentication-service-dev.macro.com` | `authentication-service.macro.com` |

`publicHostnames` lists the primary public origin's host first, then any legacy alias
hosts. Any list works: one ACM certificate covers every name (SANs), validated in the
`macro.com` zone. **The stack never creates the hosts' own DNS records**, only the
certificate's validation records: pointing a name at the ALB (`publicLoadBalancerDnsName`,
`publicLoadBalancerZoneId`) is a separate, deliberate cutover step. The private hostname's
alias record (to the PrivateLink consumer endpoint) is made here.

## Network

- Two zones by zone ID (`use1-az6`, `use1-az1`). Public `/24`s hold the NAT gateways and
  the ALB; private `/20`s hold the tasks, the database and the NLB, each routing out
  through its own zone's NAT.
- `egressIps` (stack output) are the NAT gateways' Elastic IPs: every outbound call to a
  vendor leaves from one of them. They are `protect`ed.
- Interface endpoints (KMS, Logs, ECR API and DKR, Secrets Manager, STS) and an S3
  gateway endpoint keep AWS calls off the NAT; their policies admit only this account.

## Private API

Macro's services call `https://<privateHostname>` → interface endpoint in the shared VPC
→ PrivateLink → internal NLB (TLS, the stack's ACM certificate) → tasks on 8080.
The endpoint's security group admits only agent_harness_service's and
document_storage_service's groups (DSS's from its stack output, the harness's by its
name, `agent-harness-service-sg-<stack>`). The endpoint service requires acceptance and
the stack accepts its consumer (`VpcEndpointConnectionAccepter`), so a deploy needs no
console step.

## Public edge

Internet-facing ALB: HTTP redirects to HTTPS; the HTTPS listener answers 404 to
everything except `/connect/*`, `/v1/oauth/*` and `/health`, which go to the tasks on
8081. WAF: AWS IP reputation, Bot Control (common; non-browser, HTTP-library and
data-center signals only counted, since authorization servers fetch the client metadata
document), known bad inputs, SQLi, and a rate limit of 300 requests per IP per 5 minutes
on `/connect/` and `/v1/oauth/`. Blocked and challenged requests are logged (query string
and credentials redacted) to `aws-waf-logs-connector-service-<stack>` and on to Datadog.

## Service

Fargate on the shared cluster, in the private subnets, 2 tasks minimum (autoscaling 2–4
on CPU and memory), the deployment circuit breaker with rollback, registered with both
target groups. Its group admits only the NLB (8080) and the ALB (8081). Logs go to
Datadog through FireLens (`service:connector-service`), with the standard sidecars.

**Audit events.** A log line whose `target` is `connector.audit` is also copied to the
audit log group `/connector/<stack>/audit`: the log router loads its own config file
(`logRouterScript` in `service.ts`), whose `rewrite_tag` filter re-tags a copy of those
lines and whose `cloudwatch_logs` output writes them with the task role. The original
line still goes to Datadog.

**Alarms** to the CloudTrail SNS topic: failed deployment, CPU and memory above 80%,
public target 5xx, and unhealthy targets in either target group (the NLB passes TCP and
sees no HTTP status).

## Migrations

Every deploy runs `connector_service migrate` before it updates the service:

1. The task definition `connector-service-<stack>-migrate` runs the same image (by
   digest) with `migrate`, the migration role, the migration security group and
   `APP_SECRETS_JSON` (it reads `ENVIRONMENT` and `CONNECTOR_DATABASE_URL`).
2. A `@pulumi/command` step (`migrate/run-migration.sh`) starts it with `aws ecs run-task`
   and waits up to 30 minutes for it to stop. It runs whenever the image digest (and so
   the task definition) changes, and on the first deploy after the database and its
   Doppler config exist.
3. The service `dependsOn` that step: an exit code other than 0, or a task that never
   starts, fails `pulumi up` before the service is touched, and the old tasks keep
   serving. The migration's output is in the `/connector/<stack>/migrate` log group.

`pulumi preview` doesn't run it. The deploying identity needs `ecs:RunTask`,
`ecs:DescribeTasks`, `ecs:StopTask` and `iam:PassRole` on the execution and migration
roles. To rerun a migration by hand, run the script with the same environment (the
values are in the stack: `migrationTaskDefinitionArn`, the private subnets, the
migration group).

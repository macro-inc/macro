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
| `connector-service:publicHostnames` | `[connect.dev.macro.com, connect-dev.macro.com]` | `[connect.macro.com]` |
| `connector-service:privateHostname` | `connector.dev.macro-internal.com` | `connector.macro-internal.com` |
| `connector-service:tokenIssuer` | `authentication-service-dev.macro.com` | `authentication-service.macro.com` |
| `connector-service:deployPrincipalArn` | `arn:aws:iam::569036502058:user/cdk-deploy-user` | same |
| `doppler:dopplerToken` (secret) | set with `pulumi config set --secret` | same |
| `connector-service:servedHostname` | `connector.dev.macro.com` | never |
| `connector-service:tunnelSecurityGroupName` | `gab-opensearch-tunnel` | never |
| `connector-service:tunnelHostname` | `connector-tunnel.dev.macro-internal.com` | never |
| `connector-service:extraTokenPublicKeys` | `[{kid: devtest-local-1, pem}]` | never |
| `connector-service:writeCallerConfig` | `false` | never (absent: `true`) |

The last five are dev only (see Additive dev deploy): `readSettings` refuses
each on every stack but `dev` (prod or any other name), naming the key, and `settings.test.ts` checks `Pulumi.prod.yaml`
sets none of them.

`publicHostnames` are the service's OAuth identity hosts, the origins vendors
hold byte for byte (redirect URI, CIMD client IDs): `ConnectorPublicUrl`'s
host first, then `ConnectorLegacyPublicUrl`'s (`crates/platform/config/service_urls`;
`settings.test.ts` fails when they differ). One ACM certificate covers every name
(SANs). **The stack makes no DNS record for them**: not the hosts' own (pointing
a name at the ALB, `publicLoadBalancerDnsName` / `publicLoadBalancerZoneId`, is a
separate, deliberate cutover step) and not the certificate's validation records (see
Public edge). The private hostname's alias record (to the PrivateLink consumer
endpoint) is made here, and so are the served and tunnel hosts' records (dev).

## Additive dev deploy

Dev runs beside old dev Macro Connect without changing anything it or any
other stack owns: a `pulumi preview` of dev shows only creates.

- **Served host vs identity hosts.** The service is served on
  `servedHostname` (`ConnectorHostedUrl`'s dev host, `connector.dev.macro.com`;
  `settings.test.ts` reads it from the Rust table). The stack adds it to the
  public certificate, creates its validation record in the public `macro.com`
  zone and waits on it, and points an A alias at the ALB. The identity hosts
  (`connect.dev.macro.com`, `connect-dev.macro.com`) stay on old dev Macro
  Connect, which forwards OAuth callbacks to the served host; the stack makes
  nothing for them. In prod the served host is the identity host.
- **Tunnel to the private API.** The consumer endpoint's group (the stack's
  own) admits `tunnelSecurityGroupName`'s box, an existing SSM instance in the
  shared VPC, on 443; no rule goes on any existing group. `tunnelHostname` is
  on the private certificate (validated in `macro-internal.com`) and resolves to
  `127.0.0.1`, so a local client at the end of a port-forward verifies TLS:

  ```sh
  aws ssm start-session --target <tunnel box instance id> \
    --document-name AWS-StartPortForwardingSessionToRemoteHost \
    --parameters "host=<privateEndpointDnsName>,portNumber=443,localPortNumber=18443"
  curl https://connector-tunnel.dev.macro-internal.com:18443/health
  ```

  `privateEndpointDnsName` is a stack output.

  The box and its group (`gab-opensearch-tunnel`) are not this stack's: they
  belong to another team's OpenSearch tunnel and may be deleted by their owner.
  While this stack's ingress rule references the group, AWS refuses to delete
  it (DependencyViolation); if it is gone anyway, every dev deploy of this stack
  fails at the group lookup. Then point `tunnelSecurityGroupName` at another
  SSM box's group (or give the stack its own dev-only box) and redeploy.
- **Dev test key.** `extraTokenPublicKeys` (kids `devtest-*`, PEM public keys)
  are appended after the KMS key in `CONNECTOR_TOKEN_PUBLIC_KEYS`, so a local
  signer holding the private half can mint tokens dev accepts. The binary
  accepts a `devtest-` kid only for test users (`sub` `macro|<name>@example.com`;
  any other subject is 401), so the key can't act for a real dev user, and
  refuses `devtest-` kids entirely in prod. Dev's kid is `devtest-local-1`.
- **Caller config off.** `writeCallerConfig: false` writes nothing into the
  harness's or DSS's Doppler projects (Callers): they keep the values old dev
  Macro Connect gave them.
- **Events have no receiver yet.** The deployed dev connector posts its events
  to dev cognition (`ConnectorEventsUrl`), which has no receiver and no events
  secret until the branch merges (caller config is off). Every event retries
  until `gave_up`: a growing outbox of given-up events on dev is expected, not
  a fault.
- **Set by hand in Doppler `connector-service/dev`** (the stack doesn't write
  them; a rebuilt dev needs them again, both refused by the binary in prod):
  `CONNECTOR_CALLBACK_FORWARD=connectordev:443`, without which every consent
  lands on old dev Macro Connect instead of this service (old dev Connect's
  forward key `connectordev` points at `https://connector.dev.macro.com`), and
  `CONNECTOR_EXTRA_CALLBACK_ORIGINS`, a JSON array of exact origins a local
  stack's flows may return to (a local stack's https origin, or a loopback
  recorder `http://localhost:<port>`), never a broad host.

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
name, `agent-harness-service-sg-<stack>`). The endpoint service admits only the deploy
principal (`connector-service:deployPrincipalArn`, which creates the consumer endpoint) and
accepts its connections without an acceptance step: a `VpcEndpointConnectionAccepter`
raced the endpoint's provisioning on dev's first deploy (refused "still provisioning", never
retried). Never the account root: dev and prod share the account and the NLB skips its
inbound rules for PrivateLink traffic, so any endpoint creator could reach the API. The
consumer group then gates the stack's own endpoint.

## Public edge

Internet-facing ALB: HTTP redirects to HTTPS; the HTTPS listener answers 404 to
everything except `/connect/*`, `/v1/oauth/*`, `/installed` (a marketplace install's landing page) and `/health`, which go to the tasks on
8081. WAF: AWS IP reputation, Bot Control (common; non-browser, HTTP-library and
data-center signals only counted, since authorization servers fetch the client metadata
document), known bad inputs, SQLi, and a rate limit of 300 requests per IP per 5 minutes
on `/connect/` and `/v1/oauth/`.

**Certificate validation.** These names are served today by the old Macro Connect
stack (`macro-connect-<stack>`, same account), whose certificates' DNS-validation
CNAMEs (`_<hash>.connect.dev.macro.com` etc.) are already in the `macro.com` zone. ACM
gives every certificate in an account the same validation record for a name, so
this stack's certificate validates against those records and creates none: creating
them again would put one record in two stacks (and with `allowOverwrite`, destroying
this stack would delete the other's record). The validation waits at most 15 minutes,
so a missing record fails the deploy fast. Before the old stack is destroyed, move
the records into this one (`pulumi import aws:route53/record:Record ...`) or drop
them from its state; deleting them stops both certificates from renewing. Blocked and challenged requests are logged (path, query string
and credentials redacted: `/connect/{session}` is a bearer capability) to
`aws-waf-logs-connector-service-<stack>` and on to Datadog. The rate rule matches the
path after URL-decoding and normalising it, so `/%63onnect/x` or `/health/../connect/x`
count as `/connect/x`. The HTTPS listener adds `Strict-Transport-Security:
max-age=31536000` (no `includeSubDomains`: a shared parent domain) to its own responses;
the service sends the same on every public response.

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

## Callers

agent_harness_service and document_storage_service sign connector tokens with the
token key, and the harness receives the connector's signed events. The stack is the
single source of what they need, writing it into their Doppler projects' `<dev|prd>`
config with its own (`doppler.ts`, `callerDopplerValues`; not when
`writeCallerConfig` is `false`, dev's additive deploy):

| Key | `connector-service` | `agent-harness-service` | `cloud-storage-service` (DSS) |
| --- | --- | --- | --- |
| `CONNECTOR_TOKEN_KMS_KEY_ID`: the token key's bare key ID, the `kid` in `CONNECTOR_TOKEN_PUBLIC_KEYS` | (as that list) | yes | yes |
| `CONNECTOR_EVENTS_SIGNING_SECRET`: the events HMAC key, a `RandomPassword` made once (`protect`) | yes | yes | |

The token `aud` follows from `ENVIRONMENT`; the `iss` is each caller's own
`MACRO_API_TOKEN_ISSUER`. The token key's policy names the two task roles
(`agent-harness-service-role-<env>`, `cloud-storage-service-role-<env>`) by the ARNs
their stacks export, read when this stack deploys: **replacing either role needs a
redeploy of this stack**, or its signing is refused. Neither role has a permissions
boundary or an IAM deny, the account is the organization's management account (no
SCPs), and the shared VPC has no KMS endpoint whose policy could interfere (checked
2026-12-07), so the key policy alone grants `kms:Sign`.

## Migrations

Every deploy runs `connector_service migrate` before it updates the service:

1. The task definition `connector-service-<stack>-migrate` runs the same image (by
   digest) with `migrate`, the migration role, the migration security group and
   `APP_SECRETS_JSON` (it reads `ENVIRONMENT` and `CONNECTOR_DATABASE_URL`).
2. A `@pulumi/command` step (`migrate/run-migration.sh`) starts it with `aws ecs run-task`
   and waits up to 30 minutes for it to stop. It runs whenever the image digest (and so
   the task definition) changes, and on the first deploy after the database and its
   Doppler config exist. A failed run is retried twice, a minute apart: the task reads
   `APP_SECRETS_JSON`, which Doppler's sync updates a little after this deploy writes
   `CONNECTOR_DATABASE_URL` (the first deploy, or after the database is replaced), so a
   first run can miss it. The migrator is idempotent; a real failure fails all three.
3. The service `dependsOn` that step: an exit code other than 0, or a task that never
   starts, fails `pulumi up` before the service is touched, and the old tasks keep
   serving. The migration's output is in the `/connector/<stack>/migrate` log group.

`pulumi preview` doesn't run it. The deploying identity needs `ecs:RunTask`,
`ecs:DescribeTasks`, `ecs:StopTask` and `iam:PassRole` on the execution and migration
roles. To rerun a migration by hand, run the script with the same environment (the
values are in the stack: `migrationTaskDefinitionArn`, the private subnets, the
migration group).

## First deploy of an environment

The same steps for dev and then prod; each needs the approver's explicit OK, and
agents never run them unasked. `connector-service` stays `bootstrap_pending` in
`.github/services-config.json` until prod's first deploy, so pushes to `main` and
releases skip it until then. Its `bootstrapped_environments` (`[dev]`) lets a manual
`deploy-service-generic.yml` run deploy dev meanwhile; prod is refused until it is listed.

1. **Doppler project.** Deploy the `doppler-projects` stack (its only stack is
   `prod`; it manages every project's `dev` and `prd` configs):
   `gh workflow run deploy-pulumi-stack.yml -f environment=prod -f pulumi-service-name=doppler-projects`.
   It creates the `connector-service` project and the `/doppler-sync/connector-service/<env>`
   secret the task reads. The stack's own Doppler token: `pulumi config set --secret
   doppler:dopplerToken <token> -s macro-inc/connector-service/<env>` (as
   `agent-harness-service` has; `settings.test.ts` allows the key). It
   writes three projects' `<dev|prd>` configs: `connector-service`, and its callers'
   `agent-harness-service` and `cloud-storage-service` (see Callers), so a token
   scoped to one project isn't enough. Before step 3, `aws secretsmanager describe-secret --secret-id
   /doppler-sync/connector-service/<env>/doppler` must succeed (the program reads it at
   start); if it doesn't, set one value in the Doppler config (e.g. `RUST_LOG=info`) to
   trigger the sync.
2. **Access the key policies name.** Confirm `connector-service:deployPrincipalArn`
   is the IAM principal behind the deploy workflows' `AWS_ACCESS_KEY` secret, and
   that the IAM Identity Center permission set `ConnectorBreakGlass` exists. That
   principal also needs `ecs:RunTask`, `ecs:DescribeTasks`, `ecs:StopTask` and
   `iam:PassRole` for the migration step.
3. **The stack.** `gh workflow run deploy-service-generic.yml -f service=connector-service -f environment=<env>`
   (on `main` after the merge). It builds the image, creates the network, keys,
   database, edges and secrets, writes the infra-made Doppler values, runs the
   migration task, then the service. Takes 30-60 minutes (RDS Multi-AZ, NAT).
   The tasks fail their boot check until step 4: the deploy doesn't wait for a
   steady state, so it still succeeds.
4. **Secret values.** An operator fills `connector/<env>/service` (only the
   `service.sealer` keys; the events signing key is the stack's, in Doppler) and each
   `connector/<env>/provider/<id>` with `aws secretsmanager put-secret-value
   --secret-id <name> --secret-string file:///dev/stdin` (never on the command
   line), then `aws ecs update-service --force-new-deployment` on the service.
5. **Check.** Both tasks healthy on both target groups; from a task in the shared
   VPC, `curl https://connector.<dev.>macro-internal.com/health`; from outside,
   `curl -H 'Host: <public host>' https://<albDnsName>/health` and
   `/v1/oauth/client-metadata.json` (no public DNS record exists yet: pointing the
   public hostname at `albDnsName` is a separate, approved change).
6. **Callers.** The stack already wrote what they read (Callers, above); they pick
   it up on their next deploy or `aws ecs update-service --force-new-deployment`.
   Check their `MACRO_API_TOKEN_ISSUER` equals `connector-service:tokenIssuer` (both
   are set by hand today and do).
7. **Monitoring.** The approver applies `infra/stacks/monitoring`.
8. After prod's first deploy, a one-line PR removes `bootstrap_pending`.

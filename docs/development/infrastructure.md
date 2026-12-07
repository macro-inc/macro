# Infrastructure

Macro's AWS infrastructure is Pulumi in TypeScript under `infra/`, run with Bun,
in `us-east-1`; the observability pilot (`infra/stacks/observability`) runs in
`us-east-2`. Cloudflare Workers deploy with `wrangler`, not Pulumi. This
guide covers how the code is laid out, the patterns to copy, how deploys happen,
and the traps. To add a whole service, follow the
[new service guide](../guides/new-service.md).

> **Agents never deploy.** Do not run `pulumi up`, `pulumi destroy`,
> `wrangler deploy`, `wrangler secret put`, or a deploy workflow dispatch unless the
> user explicitly asks for that deploy in this conversation. Preparing a change,
> "wiring it up", or bootstrapping is not permission. `pulumi preview` is fine.

## Layout

| Path | Contents |
| --- | --- |
| `infra/stacks/<name>/` | One Pulumi project per directory. `Pulumi.yaml` plus `Pulumi.dev.yaml` / `Pulumi.prod.yaml`. |
| `infra/packages/shared` | Constants, config singletons, typed stack references, gateway priorities, Doppler, service URLs. |
| `infra/packages/resources` | Reusable components: ALB, target group, queue, RDS, Redis, DynamoDB, Kafka, buckets, Datadog sidecars, alarms. |
| `infra/packages/service` | `EcrImage`, least-privilege DynamoDB, cluster stack reference. |
| `infra/packages/lambda` | `Lambda` component and `WorkerTrigger`. |
| `infra/packages/vpc` | IDs of the one VPC everything runs in (`get_coparse_api_vpc()`). |
| `infra/k8s/observability/aws/` | Not Pulumi: the observability EKS cluster's AWS layer, OpenTofu written in Nix (terranix), applied by hand. See its README. |
| `infra/k8s/observability/cluster/` | Not Pulumi: the observability EKS cluster's contents as nixidy modules, rendered to committed YAML that Argo CD applies from `main`. See its README. |

Stacks are `macro-inc/dev` and `macro-inc/prod`; a few are prod-only
(`monitoring`, `doppler-projects`) or dev-only (`github-runners`,
`web-app-preview`, `openbao`). The project name is usually the directory name. It matters:
Doppler, `services-config.json`, and the nix `serviceName` all key on it.

### Stack references

Stacks read each other's outputs as `macro-inc/<project>/${stack}`, so dev only
ever reads dev. Use the typed helpers in `packages/shared` rather than a raw
`StackReference`:

- `getGatewayAlb()` for the shared gateway ALB and HTTPS listener.
- `document-storage` outputs the shared ECS cluster (`cloudStorageClusterArn`);
  `packages/service/src/cluster.ts` wraps it.
- `getKafkaClusterPolicy()`, `getMacroNotify()`, `getSearchEventQueue()`,
  `getAiToolsInfra()`, and similar for other shared resources.

The first argument to `StackReference` is a logical name that must be unique in
the program; prefix it when a helper and its caller reference the same stack.
References imply deploy order, so a new reference can create a bootstrap cycle.

## The current ECS service pattern

Copy `infra/stacks/calendar-service/` or `infra/stacks/lexical-service/`. There is
no generic service component; each stack defines a small `ComponentResource` that
composes these pieces:

1. **Task role** with only the policies the service needs: `GetSecretValue` on the
   specific secret ARNs, SQS on specific queues, `getKafkaClusterPolicy()`.
2. **Image** with `EcrImage` (`docker/Dockerfile`, build arg `SERVICE_NAME`). CI
   swaps in the prebuilt Dockerfile that copies nix-built binaries; a new
   Dockerfile must be added to that map in `packages/service/src/ecr.ts`.
3. **Gateway routing** with `ServiceTargetGroup({ service: GatewayService.X,
   pathPatterns: ['/<prefix>', '/<prefix>/*'] })` on `getGatewayAlb()`.
4. **Secrets** with `DopplerEcsEnvironment(pulumi.getProject())`: an execution role
   plus one container secret, `APP_SECRETS_JSON`.
5. **Service** with `awsx.ecs.FargateService`: private subnets, the deployment
   circuit breaker with rollback, `continueBeforeSteadyState:
   DEFAULT_CONTINUE_BEFORE_STEADY_STATE`, containers `log_router`
   (`fargateLogRouterSidecarContainer`), `datadog_agent`
   (`datadogAgentContainer`), and the service, and `dependsOn` the target group's
   listener rule (ECS rejects a target group not yet attached to a listener).
6. **Autoscaling** on ALB requests per target, CPU, and memory.
7. **Alarms**: `EcsDeploymentFailureAlarm` plus CPU, memory, and target 5xx,
   routed to `CLOUD_TRAIL_SNS_TOPIC_ARN`.

Health checks, deregistration delay, and steady-state behaviour come from
`packages/resources/src/resources/ecs_deployment_defaults.ts`. The container
listens on `8080` and serves `GET /health`.

A worker with no port (SQS or Kafka consumer) follows
`infra/stacks/cloud-storage-service/slack-import-worker.ts`: no target group, an
egress-only security group, explicit CPU and memory, and a longer `stopTimeout`.

## Gateway routing

`gateway.macro.com` (`dev-gateway.macro.com` in dev) is one ALB owned by the
`gateway` stack. Services attach to its HTTPS listener with path rules.

- Rule priorities live only in `GATEWAY_PRIORITIES`
  (`packages/shared/src/gateway_priorities.ts`). Add a `GatewayService` member and
  a unique priority there; duplicates throw at load time.
- The ALB matches the lowest priority number first. A broad prefix with a lower
  number shadows yours: calendar's `/calendar` was swallowed by email-service
  until its priority was fixed.
- The ALB forwards the path unchanged, so the Rust router must also mount under
  `/<prefix>` (see `services/calendar_service/src/api.rs`).
- ALB and target group names are capped at 32 characters, including the `-tg`
  suffix.

## Secrets and configuration

How values reach code is covered by the
[config rule](../../.agents/rules/config-and-service-urls.md). For infrastructure
specifically:

- **Doppler is the source.** `infra/stacks/doppler-projects` creates one project per
  service with `lcl`, `dev`, and `prd` environments, synced to Secrets Manager at
  `/doppler-sync/<project>/<dev|prod>`. Add the service to `SERVICE_NAMES`, using
  the Pulumi project name.
- **`MacroConfig` reads only `APP_SECRETS_JSON` in ECS.** A plain container
  `environment:` entry is invisible to it. Put values that infra produces (ARNs,
  endpoints) into Doppler with a Pulumi `doppler.Secret`, as
  `infra/stacks/agent-harness-service` does; that stack then needs
  `doppler:dopplerToken` as `secure:` config. Plain `environment:` is for `ENVIRONMENT`,
  `DD_*`, and values read through `macro_env_var` or `OVERRIDE_*`.
- **Secrets go in Doppler, not Secrets Manager.** Add the value to the service's
  Doppler project; it reaches the task through `DopplerEcsEnvironment` and the
  `/doppler-sync/` sync. Creating standalone Secrets Manager secrets, putting their
  names in Pulumi config, and resolving them with
  `aws.secretsmanager.getSecretVersionOutput(...)` is the old pattern; older stacks
  still do it, don't copy them. Use `secure:` config only for the few values that
  must live in Pulumi itself.
- **Exception: the connector service's vendor OAuth client secrets.** They live in
  Secrets Manager as `connector/<stack>/provider/<provider-id>`, one per provider
  that needs its own OAuth client, so vendor client secrets stay out of the shared
  Doppler workspace that every service's project and its admins can read. The
  `connector-service` stack creates each secret without a value and gives it a
  resource policy that allows only the task role
  (`connector-service-task-<stack>`) and break-glass to read it. Values are filled
  out of band with `PutSecretValue`, never from Pulumi config or a command line,
  and the stack never reads them back. All other connector config goes through its
  `connector-service` Doppler project as usual.
- Never resolve `secretString` into a plaintext env var.

## Embedded build assets

Deployment builds use the filtered source in `nix/cloud-storage.nix`, rather than
an entire checkout. Include any new `include_str!` or `include_bytes!` assets in
its source filter. Assets generated from JavaScript are built in their own
derivation instead: the `code-mode-assets` package bundles the SDK from the Nix
`node_modules`, and every crane build of `crates/ai/code_mode/code_mode_assets` reads it
through `CODE_MODE_ASSETS_DIR`; Rust CI exports the same variable before cargo,
restoring the output from Namespace's remote cache when another job already built it. On a miss, node_modules comes from the same cache, keyed by its own store path.
Run it locally with `nix build --no-link .#code-mode-assets`.

## Other resources

| Need | Use | Example |
| --- | --- | --- |
| SQS queue + DLQ + alarms | `Queue` (`packages/resources`) named to match the `macro_queues` constant | `calendar-service/index.ts` |
| Kafka topic | Add to `crates/platform/events/macro_event_topics`, run `cargo x kafka-topics`; never hand-edit `.github/kafka-cluster-topics.json` | `kafka-cluster/topics.ts` |
| Kafka access | `getKafkaClusterPolicy()` on the task role, brokers from `bootstrapBrokersSaslIam` | `calendar-service/service.ts` |
| Lambda | `Lambda` (`packages/lambda`), binary listed under `deploy_lambdas` | `deleted-item-poller/lambda.ts` |
| Redis | `Redis` (`packages/resources`) | `calendar-service/index.ts` |
| DynamoDB | `ServiceDynamoDBTable` (least privilege), not `DynamoDBTable` (`dynamodb:*`) | `packages/service/src/dynamodb.ts` |
| Bucket | `createBucketV2` | `packages/resources/src/resources/bucket.ts` |
| Datadog monitor | `infra/stacks/monitoring` (prod only, manual deploy) | `monitoring/monitors/ai-editing.ts` |

When you add a prod queue or bucket, also add it to the local catalog in
`tooling/xtask/crates/xtask_local/src/local/resources.rs`; Pulumi does not create
local resources.

## Conventions

- Name resources `${BASE_NAME}-<thing>-${stack}` with `BASE_NAME =
  pulumi.getProject()`. Component type tokens are `my:components:<Name>`.
- Pass the stack's `tags` object (`environment`, `tech_lead`, `project`) to every
  resource; there are no default tags.
- Inside components, pass `{ parent: this }`.
- `protect` stateful or adopted resources (MacroDB, KMS keys, WAF, Kafka in prod).
  Turning off a `deploy_*` config gate destroys what it guarded.
- Remove `import:` options after adopting a resource, or the next run replaces it.
- Format with Biome; `infra/biome.jsonc` excludes files uploaded verbatim.

## Deploys

| Trigger | What runs |
| --- | --- |
| Push to `main` | `deploy_on_push.yml`: builds nix binaries and Lambdas, runs migrations on the in-VPC [`db-migrator` runner](../runbooks/db-migrator-runner.md), then `pulumi up` on dev for every service in `.github/services-config.json` |
| A `Deploy on Push` run ends, and every quarter of an hour | `dev-deploy-alert.yml`: tells Macro Alerts when Dev stops deploying ([below](#when-a-dev-deploy-alert-fires)) |
| Push to `main` changing `services/transcription_service/**` | `deploy_transcription_agent.yml`: `lk agent deploy` of the call transcription agent to the dev LiveKit Cloud project, which builds and rolls it out ([its AGENTS.md](../../services/transcription_service/AGENTS.md)) |
| Published GitHub release | `release-production.yml`: the same flow against prod, then workers, the call transcription agent, website, and web app; once the web app is deployed, `ios-app-store-publish.yml` releases the held iOS App Store version |
| `pulumi-preview` label on a pull request | `pulumi_preview_pr.yml` previews the stacks the PR changes against dev, at most 8 at once, comments, and removes the label; add it again to preview again. `PR CI` runs `code_check_infra.yml` (Biome and `tsc`) on every infra change |
| Manual | `deploy-pulumi-stack.yml`, `deploy-service-generic.yml`, `migrate-macro-db.yml`, `deploy_transcription_agent.yml` (dev or prod) |
| Manual, OpenBao only | `deploy-openbao.yml`: `pulumi preview` of `openbao/<env>` through read-only OIDC roles, then on `up` from `main` the `openbao-<env>` environment's approval and `pulumi up`. No long-lived key; the roles live in `infra/stacks/openbao-ci` (its AGENTS.md), and `deploy-pulumi-stack.yml` refuses both stacks |
| Manual, observability host only | `deploy-observability.yml`: builds the NixOS image, publishes and smoke-boots the AMI, then replaces the prod observability host (a few minutes of GoAlert downtime). `dry_run`, the default, stops before `pulumi up`. See `infra/stacks/observability/README.md`, "Deploying" |
| Merge to `main` changing `infra/k8s/observability/cluster/manifests/prod` | Argo CD on the observability EKS cluster syncs it (automatically: `macro.cluster.autoSync` is on; cluster README "Bootstrap"); PRs run `observability_cluster.yml`, which fails on a stale render or invalid manifests |

Build handoffs use Namespace artifact storage at
`handoff/<run_id>-<run_attempt>/<service>/<file>`, with a 24-hour expiry.
The shared upload wrapper retries only the explicit finalization
`DeadlineExceeded` diagnostic, at most three invocations with 5/10-second
backoff and a five-minute bound per CLI process (20-minute step bound).
Other errors, cancellation, local timeouts and exhausted retries fail the job.
It verifies the completed tarball's SHA-256 and size before each invocation and
after completion; retries never rebuild, repack or read from another attempt.
Success requires an actual zero CLI exit, not object existence or a receipt.
Namespace [versions repeated uploads](https://namespace.so/docs/architecture/storage/artifact-storage),
so a lost finalization response can leave duplicate, identical expiring versions;
this is content-safe repetition, not exactly-once publication. Each path has one
build-job producer and the archive must remain immutable while it uploads.
Both deploy-all and single-service workflows use this helper. A deploy job
downloads the newest attempt's upload, from its own attempt back to the first:
"Re-run failed jobs" keeps the builds that passed earlier, and their uploads
stay under the attempt that built them. Only a "not found" answer moves to an
older attempt; any other download error fails the job.

- Only stacks listed in `services-config.json` deploy automatically. `gateway`,
  `macrodb`, `doppler-projects`, `monitoring`, `observability`, `openbao`,
  `openbao-ci` and a few others are manual.
- `openbao` (dev and prod) is a deliberate exception to the gateway pattern:
  the vault API must never be gateway-reachable. Its account vault runs in the
  separate `macro-openbao` account behind an NLB that DSS reaches through
  PrivateLink; dev's legacy vault still has its own internal ALB. Don't copy
  either for ordinary services.
- `connector-service` (dev and prod) is the other exception: it holds users'
  vendor credentials, so its public surface stays as small as possible. Each
  stack has its own VPC (`connector-<stack>`, non-overlapping CIDR, its own NAT
  gateways and fixed egress IPs). The private API sits behind an NLB exposed
  through a PrivateLink endpoint service; its only consumer is an interface
  endpoint in the shared VPC whose security group admits only
  agent_harness_service and document_storage_service. An internet-facing ALB
  behind WAF serves only `/connect/*`, `/v1/oauth/*`, `/installed` and `/health`; every other
  path gets a 404 at the listener. Dev and prod differ only in data (hostnames,
  CIDR, OAuth clients), never in sizes or protections. Don't copy this either.
- Dev MacroDB's primary and replica are both configured as `db.t4g.large`
  (8 GiB). Replica resizing requires a separate `macrodb` deployment; dev's
  `applyImmediately` setting makes that resize interrupt replica connections.
  Resize the replica before deploying the DSS pool change through the service
  stack, and verify that old DSS tasks have drained before relying on the new
  cap. Three dev tasks permit 60 replica connections after rollout, or 120
  during a full overlap on later rollouts. The first rollout can permit 360:
  three old tasks at 100 connections each plus three new tasks at 20 each.
- Services marked `bootstrap_pending` or `deploy_enabled: false` are skipped.
  `deploy-service-generic.yml` also refuses a `bootstrap_pending` service,
  except to an environment listed in its `bootstrapped_environments` (e.g.
  `["dev"]` while prod waits on its Doppler config).
- **Migrations deploy before services** and must work with the code already
  running ([database guide](database.md)).
- **Manual deploys apply no migrations.** `deploy-service-generic.yml` and
  `deploy-pulumi-stack.yml` refuse to deploy a service with binaries or
  Lambdas while the deployed commit has a migration that is unapplied to the
  target environment or differs from what was applied there
  (`.github/actions/check-macro-db-migrations`). Run `migrate-macro-db.yml`
  for that environment first, or deploy a commit without the migration. A
  service with its own database sets `"uses_macro_db": false` in
  `.github/services-config.json` and skips this check.
- `continueBeforeSteadyState` means a green deploy job does not prove old tasks
  stopped. The circuit breaker rolls back failed deployments; otherwise roll
  forward or redeploy an older ref.

### When a Dev deploy alert fires

`dev-deploy-alert.yml` (`xtask_workflows`' `dev_deploy_alert.rs`) posts to the
Macro Alerts channel when Dev stops deploying. When it deploys again nothing is
posted (the channel webhook cannot edit or thread the failure post): the job
summary holds the recovery, and the failure post links the `Deploy on Push`
runs for the current status. It runs when a `Deploy on Push` run ends and every quarter of an
hour, and posts only when Dev's state differs from what the channel was last
told, so a failure posts once however many runs fail after it. Dev is failing
when:

- the newest deploy run that ended failed, ran out of time, failed to start,
  or was cancelled after its jobs started: by hand, by the deploy's own
  migration runner watchdog (20 minutes without a `db-migrator` runner), or
  by `cancel_stuck_cloud_storage_deploys.yml` (90 minutes after the push);
- a job of a run still going waited an hour for a runner (until that run
  ends);
- or the oldest commit on `main` Dev does not run was pushed three hours ago,
  which also catches runs that never start or end and a disabled workflow.

A push replaced by a newer one while it waited ends cancelled before any job
started; it is read past and posts nothing. The recovery waits for a run that
deploys after the alert, so a failed run re-run clears nothing while it goes.
The job runs on GitHub's own runner, apart from the deploys' Namespace and
`db-migrator` runners, and its summary says why it posted or did not.

What to do:

- **Failed jobs**: open the run and fix forward on `main`, or, when the
  failure was flaky or outside the code (a full database, an outage), re-run
  the failed jobs once it is fixed. The deploys reuse the builds that passed;
  after 24 hours those uploads have expired, so re-run all jobs instead.
- **Stuck waiting for a runner** or **cancelled while waiting**: the alert
  names the runner label. `db-migrator` is the self-hosted in-VPC runner the
  migrations run on, since they must reach the databases: follow the
  [`db-migrator` runner runbook](../runbooks/db-migrator-runner.md). A
  `namespace-profile-*` label means Namespace has no runner to give. Deploy
  jobs carry `;job.priority=` (production `10`, dev `50`), so at the
  workspace's concurrency limit they start before any queued PR CI job, which
  has none. Priority orders only waiting jobs: a deploy still waits for a
  running job to free a slot.
- **Not deployed for hours**: check that `Deploy on Push` is enabled and
  whether a run is stuck in its queue.

## Legacy patterns not to copy

- Per-service ALBs via `serviceLoadBalancer()` (auth, document cognition, MCP,
  static files). New HTTP services go on the gateway.
- Raw `aws.sqs.Queue` instead of `Queue`; `createImage`; `createServiceRole`
  (grants `dynamodb:*`).
- Lambda env vars holding resolved secret values.
- `web-app` and `website` pin `@pulumi/aws` v6. `bun run check` checks the
  web-app in its separate TypeScript project, then runs the backend-free
  web-delivery regressions in separate Bun processes.

For web bundle publication order, asset/error cache policies, and backend-free
checks, see [web-app delivery](../../infra/stacks/web-app/README.md) and
[the website CDN](../../infra/stacks/website/README.md#app-cache-policy).

Stale docs to treat with suspicion: `SLACK_IMPORT_ROLLOUT.md` (the worker is on
and receives `APP_SECRETS_JSON` now), `fusion-auth/README.md`.

## Agent backend

`agent-harness-service` is the only ECS agent service. Its process also owns
chat/completions, workspace MCP/OAuth, preview SSH/HTTP/control, routine cron
and event workers. `preview-gateway` retains
only networking, and `document-cognition` retains the retired projection queue
and public DNS record. `mcp-server` retains its public DNS record. Both hostnames
point at the shared gateway, preserving public URLs and OAuth callbacks. The
retired MCP and schedule stack programs contain no compute resources. Follow
[the cutover guide](../guides/consolidate-agent-services.md) before deployment;
old listener rules must be retired before the harness claims their priorities.

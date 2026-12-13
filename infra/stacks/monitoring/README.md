# monitoring

Datadog monitors and synthetic tests as code.

35 resources here (34 monitors and one synthetic test) already exist in
Datadog. This stack **adopts** them — it does not recreate them. `import.json`
lists every one by id. Everything else is declared here first and is created
on deploy: the prod threshold and anomaly monitors (`monitors/macrodb.ts`,
`redis.ts`, `queues.ts`, `regressions.ts`, `outlook-sync.ts`,
`routine-suggestions.ts`, `harness-runtimes.ts`, `computer-capacity.ts`, `storage-pool.ts`) and their dashboards, the rollout monitors, the GoAlert webhooks and health check, the Outlook sync, routine suggestions and agent runtime metrics, the Outlook and dev teammate retention filters, one other log-based metric, and one downtime.

## Routing

Every monitor and synthetic test notifies GoAlert through `notify.ts`, and
nothing else. GoAlert runs on the observability host (`infra/stacks/observability`)
and has two services, each with its pair of webhooks declared in `goalert.ts`:

- **Notify** (`@webhook-goalert-notify`, `@webhook-goalert-notify-close`):
  posts the alert to the Macro Alerts channel. Every warning, alert and no-data
  notification opens or updates an alert here, except a paging monitor's
  critical alert.
- **Paging** (`@webhook-goalert`, `@webhook-goalert-close`): also phones the
  on-call engineer. Only a paging monitor's `{{#is_alert}}` opens one; its
  warnings and no-data go to Notify.
- **Every recovery** closes on each service the monitor could have opened.
  Closing an alert GoAlert does not have open does nothing.
- **Re-posts come from GoAlert**: a page posts to the channel again every hour
  until someone acknowledges it; a Notify alert posts once. Monitors still renotify
  hourly (`RENOTIFY_MINUTES`); the repeat dedups into the open GoAlert alert
  (`$ALERT_CYCLE_KEY`) and reopens it if someone closed it while the monitor
  still fires.
- **Dev and staging monitors notify no one** (`notify({ pages, environment })`).
  They stay visible in Datadog; on-call is for prod.
- **Datadog never posts to the channel itself**, so each alert appears once.
  The only exception is the GoAlert health check (`goalert-health`), which
  posts straight to `@webhook-macro-alert-hook` (a webhook integration
  configured in the Datadog UI): when GoAlert is down, nothing routed through
  it arrives.
- `routing.test.ts` fails if any monitor mentions another handle or an email
  address, if anything but the health check mentions the channel webhook, or if
  a monitor lacks the renotify interval.

Paging monitors: the app-down synthetic, ALB non-200 responses and low healthy
hosts, Lambda error count, web-app source errors, macro-cache memory, RDS high
CPU, RDS storage, RDS proxy connections, the three SES reputation monitors, the
GraphQL soup DSS 5xx and DB connections monitors, macrodb blocked
connections, the AI provider account monitor, and the Stripe inbox's
dead-lettered and late-apply monitors. `error-logs-overall` notifies without paging because it crosses
its thresholds many times a day.

## Prod threshold monitors

`monitors/macrodb.ts`, `redis.ts`, `queues.ts`, `regressions.ts`,
`outlook-sync.ts`, `routine-suggestions.ts`, `harness-runtimes.ts`, `computer-capacity.ts`, `storage-pool.ts` and `search-freshness.ts` declare the prod threshold, forecast and anomaly monitors with `prodMonitor()`. The ones
on CloudWatch metrics, except those whose comment says they have no
hand-written Grafana copy (in `macrodb.ts`, `redis.ts` and `queues.ts`), have
hand-written copies in Grafana
(`infra/stacks/observability/nixos/grafana-provisioning/prod-alerts.nix`), and Grafana pages on-call for
the critical ones marked `pages` there, through GoAlert. Their Datadog copies only notify (GoAlert's
Notify service), so one incident pages once. Keep thresholds and windows in sync by hand. The error-logs
anomaly monitor reads `macro.logs.errors`, a log-based metric declared in
`regressions.ts`, because log monitors have no anomaly function.

Each of those files also declares a dashboard (MacroDB, Redis, Queue,
Regression alerts, Outlook sync, Routine suggestions, Computer capacity, Search and database saturation, and Search freshness) with one graph per monitor, titled like the monitor, its
critical and warning thresholds drawn as markers; anomaly graphs show the band
instead. Every prod monitor's message links to its dashboard. Change a query or
threshold in the graph too; `routing.test.ts` checks that each monitor has a
graph with matching markers.

## Read this before deploying

**Set the GoAlert integration keys and deploy GoAlert first.** The webhooks
need the keys, and every monitor references them:

```bash
pulumi config set --secret goalertIntegrationKey '<Generic API key of the paging service in GoAlert>'
pulumi config set --secret goalertNotifyIntegrationKey '<Generic API key of the Notify service in GoAlert>'
```

**Run the import before the first `pulumi up`.** The program declares 34
monitors that already exist in Datadog. Until `pulumi import` has told Pulumi
they exist, a deploy would create 34 duplicates — duplicate pages
included.

Adoption is a one-time local run. `pulumi import` reads Datadog and writes
Pulumi state — it does not create, modify, or pause anything in Datadog. The
Datadog keys are needed by `preview` as well: the provider validates every
monitor against `/api/v1/monitor/validate` while diffing.

```bash
cd infra/stacks/monitoring
export DD_API_KEY=... DD_APP_KEY=... DD_HOST=https://api.us5.datadoghq.com/
pulumi stack select macro-inc/prod --create
pulumi import --file import.json --out imported.generated.ts --protect --yes
pulumi refresh --yes
pulumi preview --diff
```

`--protect` matches the `adopted()` helper so state and code agree.
`imported.generated.ts` is Pulumi's own rendering of the live monitors — the
ground truth to reconcile against if the preview shows drift. Delete it after;
it must not be committed (index.ts does not import it, and a second copy of
every monitor would double-declare them).

The refresh reads the live resources back into state without changing Datadog
and records options omitted during import.

The gate is that preview:

- **34 monitors + 1 synthetic test updated, in `message` and
  `renotifyInterval` only** — the routing move to GoAlert. The two AI-editing
  monitors, already deployed from this stack, update their `message` the same
  way. `dss-errors-prod` also changes its query and critical threshold
  (150 → 800), and `rds-low-freeable-memory` its query and thresholds
  (critical 2 GB → 250 MB, warning 3 GB → 500 MB) so 2 GiB instances stop
  alerting at their normal level. `ses-bounce-rate` gains recovery thresholds
  (critical 4.5%, warning 2.5%), and `ses-high-email-sends` drops its warning
  and changes `message` to notify instead of page. Its recovery then closes
  only the Notify alert: if it is alerting at deploy, close its Paging alert
  in GoAlert by hand. `macrodb-free-storage-forecast` changes `name`,
  `query`, threshold and `message` (used bytes against the autoscaling cap),
  and the MacroDB dashboard its graph.
- **Already-deployed monitors update their `message`** (GoAlert handles instead
  of the channel), and the GraphQL soup volume, websocket upgrade, gateway
  connections and task count monitors their `query` and thresholds (volume
  and websocket upgrades also gain recovery thresholds). The DSS target group
  5xx monitor becomes a rate (`name`, `query`, thresholds, no warning) and the
  operation error-rate monitor reads `trace.graphql.server.request`.
- **125 resources to create**: 85 monitors (41 prod threshold and anomaly, 19 GraphQL soup, 9
  notification retention, 10 WhatsApp session, 1 native call push, 2 harness
  presence, 3 OAuth), 2 webhooks,
  16 log-based metrics, 9 span-based metrics and 2 APM retention filters (6, 3
  and 1 of them for Outlook sync, the other filter for dev teammate traces, 8 log-based metrics for routine
  suggestions, 1 log-based and 6 span-based metrics for agent runtimes), the
  GoAlert synthetic test, the nine prod alert dashboards, and the notification retention dashboard. If the paging
  webhooks and GoAlert synthetic are already deployed, expect only the 2
  Notify webhooks among the webhooks.
- **1 downtime to create**, muting `[PROD] Notification consumer: no
  telemetry`, which fires by design until the DSS consumer health
  instrumentation ships. Delete it then.
- **The 2026-12-05 alert cleanup**: adopted `alb-high-response-time` (prod
  only, without the legacy compare and convert ALBs), `rds-connection-anomaly`
  (without macro-db-prod) and `dynamodb-read-capacity` (without the on-demand
  connection-gateway tables) change their `query`; `sqs-work-queue-age` its
  `query` (no retired AI projection queue) and `sqs-link-maintenance-age` its
  thresholds (no warning); `graphql-soup-db-connections`, `-dss-cpu`,
  `-dss-tasks`, `-alb-bytes`, `-alb-connections` and
  `sqs-email-backfill-backlog-anomaly` are deleted (none adopted, so none
  `protect`ed); `dss-cpu-at-capacity` and `gateway-alb-rejected-connections`
  are created; the queue alerts dashboard updates.
- **Adopted `alb-non-200-responses` (`1062605`)** updates its `query` to
  exclude the scaled-to-zero legacy `macro-gql-service-lb-prod` ALB and
  changes `onMissingData` from `show_no_data` to `resolve` so zero-error /
  zero-request windows recover instead of freezing in `Alert`.
- **Adopted `rds-high-iops` (`16918920`)** updates its `query` and
  thresholds from 10,000 (warning 9,000) to MacroDB's 12,000 provisioned IOPS
  (warning 11,000), and its `message`.
- **Any other update, a replace, or a delete** — the hand-written code in
  `monitors/*.ts` drifted from the live monitor. Reconcile against
  `imported.generated.ts` before deploying.

Only then deploy: `pulumi up` locally, or **Actions → "deploy pulumi service"**
with `pulumi-service-name: monitoring`, `environment: prod` (that action
exports the DD keys from org secrets; see [Credentials](#credentials) for the
scopes its app key needs).

## Automated previews and deploys

`.github/workflows/deploy-monitoring.yml` (generated from `xtask_workflows`' `deploy_monitoring.rs`) runs `pulumi preview --stack macro-inc/prod --diff` on same-repo pull requests touching `infra/stacks/monitoring/**` (excluding `*.md`) and automatically runs serialized `pulumi up --stack macro-inc/prod` (`cancel-in-progress: false`) on pushes to `main` touching the same paths. Manual `workflow_dispatch` supports both `preview` and `up` (`main` only).

`.github/services-config.json` still omits this stack on purpose: monitors are org-global rather than per-environment — a single monitor covers both the `-dev` and `-prod` services it queries. So there is one stack, `prod`, and no `dev` counterpart. (`deploy-pulumi-stack.yml` also names the stack `macro-inc/<environment>`, hence `prod`.)

## Credentials

`deploy-cloud-storage-pulumi` exports `DD_API_KEY`, `DD_APP_KEY`, and
`DD_HOST=https://api.us5.datadoghq.com/`, which is all the Datadog provider
reads. Do not set `datadog:validate: "false"` here — a missing key should fail
the deploy rather than silently no-op.

The CI `DD_APP_KEY` is a scoped Datadog application key (`DOPPLER_CI`), shared
by every service deploy. A scope it lacks fails that resource's create, update
or read with `403 Failed permission authorization checks`. Deploying this stack
from Actions needs these scopes on it: `monitors_read`, `monitors_write`,
`monitors_downtime`, `dashboards_read`, `dashboards_write`, `synthetics_read`,
`synthetics_write`, `apm_read`, `apm_generate_metrics`,
`apm_retention_filter_read`, `apm_retention_filter_write`, `logs_read_config`,
`logs_generate_metrics`, `logs_write_pipelines`, `create_webhooks`,
`integrations_read` and `manage_integrations`. A local `pulumi up` with an unscoped key needs none of
this.

## Where transcription is most likely to be wrong

The code was written from the Datadog API's own JSON, and `tsc` validates every
field against the provider schema, so field *shapes* are right. Values that the
provider models differently from the API are the risk, and these are the spots:

- `monitors/logs.ts` `error-logs-overall` and `monitors/rum.ts`
  `web-app-source-errors-prod` use `formula()` queries with `variables`. The API
  returns one `compute` object per variable; the provider takes a `computes`
  list. The API also carries `additionalProperties.storage: "hot"` on each
  variable, which provider 4.68 cannot express at all.
- `monitors/rds.ts` `rds-connection-anomaly` is an anomaly monitor, so its
  `monitorThresholdWindows` are required rather than optional.
- `synthetics.ts` reproduces Datadog's default notification template verbatim,
  with backticks escaped for the template literal. Drift there changes alert
  *text*, not alert behavior.
- `onMissingData` values are the API's snake_case (`show_no_data`). Pulumi's
  generated docs camelCase them; the provider forwards the string as-is.
- All adopted monitors have `requireFullWindow: false`; `adopted()` preserves
  that setting instead of the provider's default of `true`.
- Datadog omits `newHostDelay` on monitors using `newGroupDelay`, but provider
  4.68 defaults it to 300. Imported nulls can cause perpetual updates. After
  backing up state and verifying that each affected monitor is not grouped by
  `host`, normalize only its input/output `newHostDelay` to 300 in Pulumi state.
  The helper declares that same default. Host delay is ignored for these
  monitors; group delay stays unchanged. Verify again with `preview --refresh`
  and compare the live Datadog definitions before deploying.
- The existing APM latency monitor is a draft. Keep its `draftStatus` explicit
  so adoption does not publish it. RUM monitors omit the log-only
  `enableLogsSample` and `groupbySimpleMonitor` options.

## Drift

A code-managed monitor edited in the UI is reverted on the next deploy of this
stack; PR previews (`deploy-monitoring.yml`) surface drift before merge. Reach
for `restrictedRoles` if convention stops being enough.

## Adding a monitor

Add a prod threshold or anomaly monitor with `prodMonitor()` in the matching
`monitors/*.ts`, a `thresholdGraph()` for it on that file's dashboard, and its Grafana copy in `prod-alerts.nix` when the metric is in
CloudWatch and its dimensions are a fixed list. Declare anything else with `new datadog.Monitor(...)`, ending its
message with `notify({ pages })` and setting `renotifyInterval: RENOTIFY_MINUTES`. Use the `adopted()` helper only
for monitors that already exist in Datadog — it sets `protect`, which is there
to stop a program that no longer declares a pre-existing monitor from deleting
it, and the hourly renotify default.

The MemoryDB (`cloud-storage-cache-*`) and burst-balance monitors report no
data; retire them in a separate commit that drops `protect` first.

## AI-editing coverage

The caller-side log alert matches `editing worker returned` for non-2xx HTTP
responses and `editing worker request failed` for transport failures. The latter
requires the updated `ReqwestEditingWorkerClient` to be deployed in the caller
services; creating the monitor alone does not add that telemetry.

Neither new alert detects successful responses that apply no edits, or failures
during periods without editing requests. The end-to-end canary remains a
follow-up.

## Native call push coverage

`monitors/calls.ts` adds one log monitor that alerts on any rejected iOS or
Android call push, excluding stale device registrations.

It sees only publishes SNS rejects. A push that SNS accepts and the device then
drops leaves no backend trace.

## OAuth connection coverage

`monitors/oauth.ts` adds three production log monitors through GoAlert's
Notify service. They post to the alerts channel without phoning on-call,
renotify hourly, and recover when their rolling count falls below the threshold:

| Signal | Threshold | First check |
| --- | --- | --- |
| Linked GitHub token lookup errors | 3 in 15 minutes | Internal auth response and the caller's resolved authentication-service key; user OAuth can succeed while this lookup fails. |
| Native MCP token exchange/provider rejection or Pipedream connection failure | 3 in 1 hour | Provider error, redirect URL, scopes, app configuration and organization permissions. Explicit `access_denied`, `user_cancelled` and `user_canceled` codes are excluded. |
| OAuth client rejection codes in `error` or `reason` | 1 in 15 minutes | Client ID/secret, app status and allowed grant types for `invalid_client`, `unauthorized_client` or `incorrect_client_credentials`. |

The first two read existing logs from the `connectors` crate's native and Pipedream stacks;
the third is provider-independent. Log samples are not included in notifications;
follow the filtered log links for investigation. The linked-token log was
verified in production during the internal-key failure. Ordinary unlinked or
expired GitHub grants return no token rather than emitting that failure log.

These are failure signals, not synthetic sign-in tests. They cannot detect an
unused provider breaking, a browser-only failure, or an error that is not
logged in one of these forms. Repeated failures from one user's permissions
can trigger the flow monitor and need triage. Generic HTTP 401s, `invalid_grant`,
and routine expired grants do not by themselves trigger the client-rejection
monitor. Recovery means the error count fell below threshold, not that a sign-in succeeded.

A stored MCP server's token refresh (agent-harness-service) runs in an
`mcp_oauth.refresh` span under `mcp_oauth.server_access`, with `source`,
`source_app` (the server's host), `connection` and `owner` (opaque hashes),
`client_kind` (`dynamic_registration` or `client_metadata_document`),
`error_code`, `outcome` and `expired_for_secs`. A refusal of a client
registered for one grant (`invalid_client` on a `dynamic_registration`
client) or of a refresh token (`invalid_grant`) ends that grant: its refresh
token is dropped, one warning "MCP OAuth refresh refused for good" is logged,
and later calls answer "authorization required" without asking the server. A
refusal of Macro's shared client (`client_metadata_document`) is still logged
as an error and trips the client-rejection monitor. To tell one dead grant
from an app-wide fault, count distinct `connection` values on
`{ name = "mcp_oauth.refresh" && span.error_code = "invalid_client" }` in Tempo.

After deploying a credential fix, verify the internal token lookup succeeds
and a read-only MCP tool call works with the linked account. This stack needs
its own explicitly approved manual deployment; merging the service fix does
not activate these alerts.

## GraphQL soup rollout coverage

`monitors/graphql-soup.ts` declares 15 monitors for GraphQL soup, added for
its rollout: GraphQL latency, errors and volume, per-operation errors and latency,
unauthenticated mutations, websocket upgrades, cloud-storage-service memory,
5xx and CPU at its task cap, gateway ALB connection
rejections, and web-app cache logs.

Resolver errors still return HTTP 200, so the endpoint error monitors are
proxies; the per-operation monitors read the `graphql.execute` span instead.

## Notification retention coverage

`monitors/notification-retention.ts` adds **nine monitors and one dashboard**:
per-environment consumer backlog, unhealthy telemetry, missing telemetry, and
failed delete publication, plus a cross-environment retention trace-flush alarm.
The dashboard URL is exported as `notificationRetentionDashboardUrl`.

Deploy the notification consumer instrumentation in DSS before these monitors;
otherwise the missing-telemetry alerts intentionally fire. Until it ships, a
downtime in `notification-retention.ts` mutes the prod one; delete the downtime
once the instrumentation is deployed. This monitoring stack
still requires a separate, explicitly approved manual deployment. Adopted
monitors may change only as the gate above lists.

Consumers are intentionally ungrouped and do not commit offsets, so native MSK
consumer-group lag is not meaningful. The new logs expose broker high watermark
minus application position, not committed position. Unknown/stale measurements
are omitted rather than graphed as zero. Alerts are per consumer instance so one
healthy process cannot mask a lagging one; retired-instance alerts resolve on
missing data, while a separate monitor catches loss of all telemetry in an env.
The initial backlog thresholds (warning 100, critical 1000 averaged over five
minutes) need review against live baselines before production cleanup.

These signals do not acknowledge delivery through PostgreSQL NOTIFY or WebSockets.
See [the rollout runbook](../../../docs/runbooks/notification-retention.md) for
limitations and the post-deploy verification gates.

## AI provider coverage

`monitors/ai-providers.ts` adds **four monitors, one dashboard, two log-based
metrics and one span-based metric** for Macro's AI provider accounts. Its
header lists every log and span field it reads; [the
runbook](../../../docs/runbooks/ai-providers.md) covers each alert.

- A provider refusing Macro's key as suspended or out of credit pages from the
  Rust services' `ai provider account unavailable` log, and notifies from the
  AI editing worker's `ai.provider_account_unavailable` span.
- Month-to-date priced spend, from the `ai usage priced` log, warns at 50% and
  80% of a provider's monthly cap and alerts at 100%. `MONTHLY_CAPS` lists only
  documented caps: Fireworks ($30). The spend monitors use a calendar-month
  cumulative window (`current_1mo`).

Deploy the services that emit those logs and the span before these; until then
the metrics are empty and the monitors do not alert.

## Outlook sync coverage

`monitors/outlook-sync.ts` adds **six monitors, one dashboard, six log-based
metrics, three span-based metrics and one APM retention filter** for Outlook
mailbox sync in the email-service pubsub workers. Its header lists every field
it reads; [the runbook](../../../docs/runbooks/outlook-sync.md) covers each
alert.

Deploy the email-service release that emits the `outlook mailbox health` log,
the `outlook.sync.*` spans and the Graph and token span fields before these.
Until then every Outlook metric is empty and the monitors have no data; they
do not alert. Span-based metrics count spans from deploy onward, not before.

The mailbox metrics are tagged by `link_id`, so each Outlook mailbox adds about
30 custom metrics (six distributions of five aggregations each). Revisit the
per-mailbox tags before Outlook leaves its rollout flag.

Thresholds come from the first production import (2026-11-03, two mailboxes,
about 2,100 messages in 15 minutes); retune them against a few weeks of data.
The reauthorization thresholds have no baseline yet.

## Routine suggestions coverage

`monitors/routine-suggestions.ts` adds **one monitor, one dashboard and eight
log-based metrics** for routine suggestions in agent-harness-service. Its
header lists every log field it reads;
[the runbook](../../../docs/runbooks/routine-suggestions.md) covers the alert
and where each generation's trace is.

The dashboard shows generations by outcome, the fallback rate (generations
that left Macro's templates only), time to first suggestion, per-surface fill,
rejected suggestions, and saves and dismissals by surface, origin and kind.
The monitor notifies when more than 10% of an hour's finished generations,
plus two, fail; it does not page while suggestions are behind
`enable-routine-suggestions`.

Deploy the agent-harness-service release that emits the
`routine_suggestions.*` logs before these. Log-based metrics count from deploy
onward. There is no baseline yet; the 10% threshold is a starting point.

## Database saturation coverage

`monitors/macrodb.ts` adds a monitor on instance I/O credits
(`EBSIOBalance%`) for the prod instances that report a balance (the read
replica today; the primary has reported none since its resize on 2026-10-28), with graphs of read plus write IOPS
against the provisioned storage IOPS, disk queue depth and throughput credits beside
it, and a Grafana copy. `monitors/storage-pool.ts` adds **one monitor and one
dashboard** for cloud-storage-service pool waits, per pool. Neither pages.
[The runbook](../../../docs/runbooks/macrodb.md#io-credits) covers both.

The pool monitor and the pool graphs read `db.client.connection.*` metrics and
have no prod data until the cloud-storage-service release that records them.
A minute without a wait exports no points, so the monitor counts it as 0 and
does not alert on missing data. Tasks carry no per-task tag, so every pool
query takes `max` and the graphs split by availability zone. The thresholds
are provisional until prod has a week of data. The dashboard's `env` and `db` variables switch it to
dev; the monitors are prod only.

## Agent runtime coverage

`monitors/harness-runtimes.ts` adds **four monitors, one dashboard, six
span-based metrics and one log-based metric** for agent-harness-service
runtimes. Its header lists every field it reads;
[the runbook](../../../docs/runbooks/agent-harness-runtimes.md) covers each
alert. None of them page.

Per runtime, the monitors notify when one dials more than 15 times in
15 minutes or lists more than 500 sessions to reattach; across the service,
when it logs more than 1,000 tokio runtime starvation warnings in 15 minutes;
and per task, when its resident memory passes 75% of its limit over 15
minutes.
Over the seven days to 2026-11-10 quiet 15 minutes stayed at or under 12
dials, 263 sessions and 451 warnings. Every reattach storm crossed the
sessions or dials threshold and the starvation one; the storm at 17:15Z on
2026-11-10 was one runtime listing about 1,450 sessions in three dials.

The eager, lazy and skipped metrics stay empty until the agent-harness-service
release that records those span fields; the dials, sessions and starvation
metrics read fields prod emits today. Span-based metrics count from deploy
onward.

## Kafka consumer lag coverage

`monitors/queues.ts` adds **two monitors** on every prod consumer group's
committed-offset lag per topic (`aws.kafka.sum_offset_lag`, multi-alert by
`consumer_group` and `topic`), and a Kafka consumer lag group on the Queue
alerts dashboard. Neither pages, and neither has a hand-written Grafana copy:
those list CloudWatch dimensions exactly, and the groups and topics change
with the code. Their Grafana shadow rules
(`infra/stacks/observability/nixos/grafana-provisioning/datadog/queues.nix`)
find the groups and topics with a CloudWatch search. [The runbook](../../../docs/runbooks/queues.md#kafka-consumer-lag)
covers both.

- **Not caught up in a day** (sustained backlog): the lowest 5-minute sample
  of lag has not dropped below 100 in 24 hours, over a full day of data. Over
  the 30 days to 2026-11-18, outside the search-processing-service backlog
  below, the highest any group's lag stayed for a whole day was 17, so one
  floor fits every group and topic. For a group that had caught up on a topic
  that gets 100 events within hours, the first alert leaves about six of the
  seven retention days. A stalled group on a topic with fewer than about 20
  events a day, or a stuck partition on one with fewer than about 100, can
  lose events before it fires, and a group replaying a topic from its start
  can already be days behind.
- **Far behind** (ceiling): the 15-minute average lag is above 5M, warning at
  2M. Ordinary bursts peaked at 0.95M on search-processing-service's
  `macro.email`, the busiest topic, and under 135k on every other group and
  topic.

In that backtest, both fired only for search-processing-service, whose
`macro.email` backlog grew from 2.1M to 28.4M from 2026-11-09: the warning by
23:30Z on 11-09, the day-long alert by 14:00Z on 11-10 (and by 15:00Z on its
`macro.documents`, `macro.calendar`, `macro.agent_session_lifecycle`,
`macro.properties` and `macro.messages` lag) and the critical by 17:30Z on
11-10. The 10-28 and 11-04 bursts stayed quiet, and no other group fired.

Lag goes missing while a group rebalances, and the monitors do not notify on
missing data: a crash-looping consumer shows gaps, not an alert. The day-long
monitor also skips a group whose day has more than three hours without data,
or none in its first hour, and keeps its last state; the far-behind monitor
still covers a large backlog. Consumers that
commit no offsets, such as the independent notification consumers, report no
lag ([Notification retention coverage](#notification-retention-coverage)).
## Firecracker computer coverage

`monitors/firecracker.ts` adds **nine monitors, one dashboard and one
span-based distribution**. The header is the contract with host-agent
instrumentation and fleet admission telemetry; [the
runbook](../../../docs/runbooks/firecracker-computers.md) covers activation and
incident response.

Deploy the host and fleet producers and configure each host's local Datadog
agent before activating these monitors. The collector hostname must match the
fleet host name. The restore distribution explicitly enables percentiles and
counts successful `source:golden|hibernation` launches through vCPU resume, excluding
queue wait and guest readiness. It has no historical backfill. Missing readiness
alerts after five minutes for previously reporting hosts; idle event counters
and percentiles do not alert on missing data. Validate a new host's telemetry
before admitting purchases, since a host that never reports cannot form a group.

Memory compares current usage with the configured admission high watermark,
not an assumed percentage or historical peak. The drift gauge counts unresolved
objects/errors; repaired drift counters do not page. Agent health, memory
pressure and secret-scan refusals page; other failures notify without paging.
Thresholds are provisional until a production baseline exists.

The authenticated preview must add only these eleven resources for this change
and preserve the existing adopted-resource constraints above. An offline Pulumi
mock run checks resource definitions and routing but does not validate Datadog
query syntax or inspect production drift. No monitor deployment is implied by
merging this code.

## IMAP saved credential recovery

`monitors/imap-credentials.ts` declares two span counters, a dashboard and two non-paging monitors: five verified damage classifications in ten minutes, or any five-percent fleet-guard activation. Counts are classification attempts, not distinct accounts. The engine guard itself uses distinct accounts. Only env is a metric dimension; credentials, mailbox ids, key ARNs and contexts never appear. These resources are new and are not deployed by this PR. See [recovery and triage](../../../docs/architecture/imap-engine.md#saved-credential-recovery).

## IMAP host catch-up

`monitors/imap-host-catchup.ts` declares two span counters, one dashboard and
two non-paging monitors. One counts callback attempts still pending after five
minutes; the other counts catch-up pages with failed rows or deferred work aged
at least five minutes. The ten-minute window can outlast recovery. These are
repeated attempts, not distinct accounts, and only env is a metric dimension.
They are code-only resources, not deployed by this PR. See
[host catch-up triage](../../../docs/architecture/imap-engine.md#host-catch-up-after-restart).

## Mailbox work backlog

`monitors/imap-mailbox-backlog.ts` declares span counters and age
distributions, one dashboard and non-paging monitors for mailbox work that
waits: commands, drafts and projection events a claim could not decode and
deferred unchanged (one monitor fires on any deferral in 30 minutes, another
when the oldest has waited a day); IMAP Sent copies left unresolved round after
round; and IMAP sends whose outcome has stayed Unknown for over an hour. Counts are claim attempts, not distinct
mailboxes, and only env is a metric dimension. They are code-only resources,
not deployed by this PR. See the
[mailbox worker architecture](../../../docs/architecture/email-backend.md#imap-integration).

## Deployment and translation coverage

`monitors/deployments.ts` adds two event monitors on the AWS integration's ECS
events: any service whose deployment fails and is rolled back by the circuit
breaker, per cluster and service. The prod one notifies without paging; the dev
one (clusters named `*dev*`) notifies no one. Deploys don't wait for the
rollout (`continueBeforeSteadyState`), so this is the only signal that a
release did not ship.

`monitors/translation.ts` adds four span-based metrics and two non-paging prod
monitors on agent-harness-service's `translation.translate` server-side
failures and its `lexical.text_mask` calls to lexical-service. Each fires when
an hour's failures pass 25% of its requests plus 10 (warning at 10%). There is
no baseline yet; span-based metrics count from deploy onward.

`log-pipelines.ts` declares one log pipeline that files lexical-service stderr
lines (console errors, stack traces, Bun's fatal errors) as `error`. Expect the
per-service error-log anomaly monitor to fire once for lexical-service after
deploy, until its baseline adapts.

The authenticated preview must add only these 9 resources (4 monitors, 4
span-based metrics, 1 log pipeline) for this change.

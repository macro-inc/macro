# Datadog monitors in Grafana

Generated from `infra/stacks/observability/nixos/grafana-provisioning/datadog/`
by `nix run .#render` in `infra/k8s/observability/cluster`; edit those files.

Datadog monitors from `infra/stacks/monitoring/monitors/`, by source file,
and the Grafana alert rules each became; a monitor not listed is not ported
yet. Ported rules run in shadow, in the folder
`Datadog shadow` with the label `shadow=datadog`: they notify GoAlert's
Notify service and never page, and a monitor that sends nothing in Datadog
sends nothing here. A group switches over, paging or notifying as its
Datadog monitors do, once its rules have fired when Datadog did.

How a rule reads: each input is queried over its window, ending its delay
before now (Datadog's evaluation delay), and reduced to one value per
series; the value is computed from them, and the rule fires when it passes
the threshold. Warning and critical are exclusive bands, except where a
translation says the warning can fire while a critical holds. No datapoints
never fires and resolves a firing rule, unless noted. Grafana ends a
CloudWatch query on the next whole minute, so each CloudWatch input starts
a minute later than its window says, to read exactly that window. Rule state history is in Loki,
`{from="state-history", group=~"Datadog .*"} | json`.

How a comparison reads: a replay evaluates the rule's queries as rendered
once a minute against their history (CloudWatch's one-minute metrics, or
Loki's logs as a range query with a one-minute step) and lines it up, group
by group, with Datadog's alert events, from the state each Datadog group
was in when the window opened. Episodes (a run of warning or critical
minutes) match when they overlap within 10 minutes. The replay reads
complete data on minute boundaries, which Grafana evaluating live doesn't,
so a minute of lead or lag is within its error; a rule in a group that
runs every five or fifteen minutes is still replayed every minute, so live
it can start up to its interval later. Live is the rule running in
Grafana.

Of 166 monitors, 127 are ported, 15 were Grafana rules already and 24 are not ported.

| Monitor | Datadog | Route | Grafana |
| --- | --- | --- | --- |
| `computer-billing-removal-abandoned-prod` | not deployed | page | ported, 1 rule |
| `computer-purchase-refund-abandoned-prod` | not deployed | page | ported, 1 rule |
| `computer-purchase-refund-unmatched-prod` | not deployed | page | ported, 1 rule |
| `computer-needs-operator-prod` | not deployed | page | ported, 1 rule |
| `computer-agent-invite-undo-abandoned-prod` | not deployed | notify | ported, 1 rule |
| `computer-billing-removal-abandoned-dev` | not deployed | silent | ported, 1 rule |
| `computer-purchase-refund-abandoned-dev` | not deployed | silent | ported, 1 rule |
| `computer-purchase-refund-unmatched-dev` | not deployed | silent | ported, 1 rule |
| `computer-agent-invite-undo-abandoned-dev` | not deployed | silent | ported, 1 rule |
| `computer-needs-operator-dev` | not deployed | silent | ported, 1 rule |
| `stripe-inbox-dead-letter-prod` | not deployed | page | ported, 1 rule |
| `stripe-inbox-backlog-prod` | not deployed | page | ported, 1 rule |
| `stripe-inbox-dead-letter-dev` | not deployed | silent | ported, 1 rule |
| `stripe-inbox-backlog-dev` | not deployed | silent | ported, 1 rule |
| `stripe-audit-mismatch-prod` | not deployed | notify | ported, 1 rule |
| `stripe-audit-mismatch-dev` | not deployed | silent | ported, 1 rule |
| `harness-presence-disagreement-prod` | not deployed | notify | ported, 1 rule |
| `harness-presence-disagreement-dev` | not deployed | silent | ported, 1 rule |
| `whatsapp-session-unowned-accounts-prod` | [23404559](https://us5.datadoghq.com/monitors/23404559) | notify | ported, 1 rule |
| `whatsapp-session-reconnect-churn-prod` | [23404557](https://us5.datadoghq.com/monitors/23404557) | notify | ported, 2 rules |
| `whatsapp-session-unknown-sends-prod` | [23404570](https://us5.datadoghq.com/monitors/23404570) | notify | ported, 2 rules |
| `whatsapp-session-inbound-lag-prod` | [23404552](https://us5.datadoghq.com/monitors/23404552) | notify | ported, 2 rules |
| `whatsapp-session-drain-duration-prod` | [23404558](https://us5.datadoghq.com/monitors/23404558) | notify | ported, 2 rules |
| `whatsapp-session-unowned-accounts-dev` | [23404555](https://us5.datadoghq.com/monitors/23404555) | silent | ported, 1 rule |
| `whatsapp-session-reconnect-churn-dev` | [23404561](https://us5.datadoghq.com/monitors/23404561) | silent | ported, 2 rules |
| `whatsapp-session-unknown-sends-dev` | [23404562](https://us5.datadoghq.com/monitors/23404562) | silent | ported, 2 rules |
| `whatsapp-session-inbound-lag-dev` | [23404560](https://us5.datadoghq.com/monitors/23404560) | silent | ported, 2 rules |
| `whatsapp-session-drain-duration-dev` | [23404563](https://us5.datadoghq.com/monitors/23404563) | silent | ported, 2 rules |
| `notification-consumer-backlog-prod` | [23404564](https://us5.datadoghq.com/monitors/23404564) | notify | ported, 2 rules |
| `notification-consumer-health-prod` | [23404553](https://us5.datadoghq.com/monitors/23404553) | notify | ported, 1 rule |
| `notification-consumer-heartbeat-prod` | [23404567](https://us5.datadoghq.com/monitors/23404567) | silent | ported, 1 rule |
| `notification-delete-publication-prod` | [23404554](https://us5.datadoghq.com/monitors/23404554) | notify | ported, 1 rule |
| `notification-consumer-backlog-dev` | [23404566](https://us5.datadoghq.com/monitors/23404566) | silent | ported, 2 rules |
| `notification-consumer-health-dev` | [23404568](https://us5.datadoghq.com/monitors/23404568) | silent | ported, 1 rule |
| `notification-consumer-heartbeat-dev` | [23404571](https://us5.datadoghq.com/monitors/23404571) | silent | ported, 1 rule |
| `notification-delete-publication-dev` | [23404565](https://us5.datadoghq.com/monitors/23404565) | silent | ported, 1 rule |
| `notification-retention-telemetry-export` | [23404556](https://us5.datadoghq.com/monitors/23404556) | notify | not ported |
| `native-call-push-failing` | [23404575](https://us5.datadoghq.com/monitors/23404575) | notify | ported, 1 rule |
| `oauth-linked-token-lookup-failing` | not deployed | notify | ported, 1 rule |
| `oauth-connection-flow-failing` | not deployed | notify | ported, 1 rule |
| `oauth-client-credentials-rejected` | not deployed | notify | ported, 1 rule |
| `ai-editing-requests-failing` | [22779855](https://us5.datadoghq.com/monitors/22779855) | notify | ported, 2 rules |
| `ai-editing-worker-errors` | [22779854](https://us5.datadoghq.com/monitors/22779854) | notify | ported, 2 rules |
| `macroai-error-logs` | [440085](https://us5.datadoghq.com/monitors/440085) | notify | not ported |
| `macroapi-error-logs` | [440088](https://us5.datadoghq.com/monitors/440088) | notify | not ported |
| `dss-errors-dev` | [1013923](https://us5.datadoghq.com/monitors/1013923) | silent | ported, 2 rules |
| `dss-errors-prod` | [1062128](https://us5.datadoghq.com/monitors/1062128) | notify | ported, 1 rule |
| `error-logs-overall` | [1067730](https://us5.datadoghq.com/monitors/1067730) | notify | ported, 2 rules |
| `graphql-redis-connect` | [1082626](https://us5.datadoghq.com/monitors/1082626) | notify | not ported |
| `high-channel-invites` | [1333499](https://us5.datadoghq.com/monitors/1333499) | notify | not ported |
| `channel-invite-spam-dev` | [4876245](https://us5.datadoghq.com/monitors/4876245) | silent | not ported |
| `channel-invite-spam-prod` | [4876618](https://us5.datadoghq.com/monitors/4876618) | notify | not ported |
| `rds-proxy-connections` | [1076524](https://us5.datadoghq.com/monitors/1076524) | page | ported, 1 rule |
| `rds-high-cpu` | [1062630](https://us5.datadoghq.com/monitors/1062630) | page | ported, 2 rules |
| `rds-connection-anomaly` | [6120237](https://us5.datadoghq.com/monitors/6120237) | notify | ported, 1 rule |
| `macrodb-low-burst-balance` | [1062636](https://us5.datadoghq.com/monitors/1062636) | notify | not ported |
| `rds-low-freeable-memory` | [16918778](https://us5.datadoghq.com/monitors/16918778) | notify | ported, 4 rules |
| `rds-high-iops` | [16918920](https://us5.datadoghq.com/monitors/16918920) | notify | ported, 4 rules |
| `rds-storage-utilization` | [6120132](https://us5.datadoghq.com/monitors/6120132) | page | ported, 18 rules |
| `ses-complaint-rate` | [4178105](https://us5.datadoghq.com/monitors/4178105) | page | ported, 1 rule |
| `ses-bounce-rate` | [1333601](https://us5.datadoghq.com/monitors/1333601) | page | ported, 2 rules |
| `ses-high-email-sends` | [4757927](https://us5.datadoghq.com/monitors/4757927) | page | ported, 2 rules |
| `macro-cache-available-memory-low` | [1062487](https://us5.datadoghq.com/monitors/1062487) | page | ported, 2 rules |
| `cloud-storage-cache-high-cpu` | [1062685](https://us5.datadoghq.com/monitors/1062685) | notify | not ported |
| `cloud-storage-cache-low-memory` | [1062687](https://us5.datadoghq.com/monitors/1062687) | notify | not ported |
| `graphql-soup-dss-5xx` | [23404593](https://us5.datadoghq.com/monitors/23404593) | page | ported, 2 rules |
| `graphql-soup-db-connections` | [23404592](https://us5.datadoghq.com/monitors/23404592) | page | ported, 2 rules |
| `graphql-soup-dss-cpu` | [23404584](https://us5.datadoghq.com/monitors/23404584) | notify | ported, 2 rules |
| `graphql-soup-dss-memory` | [23404579](https://us5.datadoghq.com/monitors/23404579) | notify | ported, 2 rules |
| `graphql-soup-dss-tasks` | [23404586](https://us5.datadoghq.com/monitors/23404586) | notify | ported, 2 rules |
| `graphql-soup-db-cpu` | [23404585](https://us5.datadoghq.com/monitors/23404585) | notify | ported, 2 rules |
| `graphql-soup-alb-bytes` | [23404578](https://us5.datadoghq.com/monitors/23404578) | notify | ported, 2 rules |
| `graphql-soup-alb-connections` | [23404583](https://us5.datadoghq.com/monitors/23404583) | notify | ported, 2 rules |
| `graphql-soup-resolver-error-logs` | [23404573](https://us5.datadoghq.com/monitors/23404573) | notify | ported, 2 rules |
| `graphql-soup-web-cache-logs` | [23404589](https://us5.datadoghq.com/monitors/23404589) | notify | ported, 2 rules |
| `graphql-soup-latency-p50` | [23404569](https://us5.datadoghq.com/monitors/23404569) | notify | ported, 2 rules |
| `graphql-soup-latency-p95` | [23404581](https://us5.datadoghq.com/monitors/23404581) | notify | ported, 2 rules |
| `graphql-soup-error-spans` | [23404572](https://us5.datadoghq.com/monitors/23404572) | notify | ported, 2 rules |
| `graphql-soup-operation-errors` | [23404574](https://us5.datadoghq.com/monitors/23404574) | notify | not ported |
| `graphql-soup-operation-error-rate` | [23404582](https://us5.datadoghq.com/monitors/23404582) | notify | not ported |
| `graphql-soup-operation-latency-p95` | [23404587](https://us5.datadoghq.com/monitors/23404587) | notify | not ported |
| `graphql-soup-unauthenticated-mutations` | [23404588](https://us5.datadoghq.com/monitors/23404588) | notify | not ported |
| `graphql-soup-request-volume` | [23404577](https://us5.datadoghq.com/monitors/23404577) | notify | ported, 2 rules |
| `graphql-soup-websocket-surge` | [23404580](https://us5.datadoghq.com/monitors/23404580) | notify | ported, 2 rules |
| `alb-low-healthy-hosts` | [16891631](https://us5.datadoghq.com/monitors/16891631) | page | ported, 2 rules |
| `alb-non-200-responses` | [1062605](https://us5.datadoghq.com/monitors/1062605) | page | ported, 4 rules |
| `alb-high-response-time` | [16891718](https://us5.datadoghq.com/monitors/16891718) | notify | ported, 2 rules |
| `lambda-error-count` | [1065393](https://us5.datadoghq.com/monitors/1065393) | page | ported, 2 rules |
| `document-text-extractor-prod` | [1291765](https://us5.datadoghq.com/monitors/1291765) | notify | ported, 2 rules |
| `document-text-extractor-dev` | [1291772](https://us5.datadoghq.com/monitors/1291772) | silent | ported, 2 rules |
| `ecs-high-cpu` | [1062688](https://us5.datadoghq.com/monitors/1062688) | notify | ported, 2 rules |
| `web-app-source-errors-prod` | [1189349](https://us5.datadoghq.com/monitors/1189349) | page | not ported |
| `web-app-errors-staging` | [1177082](https://us5.datadoghq.com/monitors/1177082) | silent | not ported |
| `ai-provider-account-unavailable` | not deployed | page | ported, 1 rule |
| `ai-editing-provider-account-unavailable` | not deployed | notify | ported, 1 rule |
| `ai-fireworks-spend-nearing-cap` | not deployed | notify | ported, 2 rules |
| `ai-fireworks-spend-reached-cap` | not deployed | notify | ported, 1 rule |
| `agent-tool-failures` | not deployed | notify | ported, 2 rules |
| `computer-fleet-capacity` | not deployed | notify | ported, 2 rules |
| `computer-host-capacity` | not deployed | notify | ported, 2 rules |
| `firecracker-golden-secret-refused` | not deployed | page | not ported |
| `firecracker-host-memory` | not deployed | page | ported, 1 rule |
| `firecracker-host-unhealthy` | not deployed | page | not ported |
| `firecracker-golden-failures` | not deployed | notify | not ported |
| `firecracker-reconcile-drift` | not deployed | notify | not ported |
| `firecracker-restore-latency` | not deployed | notify | ported, 2 rules |
| `firecracker-create-failures` | not deployed | notify | not ported |
| `firecracker-hibernate-failures` | not deployed | notify | not ported |
| `firecracker-wake-failures` | not deployed | notify | not ported |
| `agent-runtime-reattach-dials` | not deployed | notify | ported, 1 rule |
| `agent-runtime-reattach-sessions` | not deployed | notify | ported, 1 rule |
| `agent-harness-runtime-starvation` | not deployed | notify | ported, 1 rule |
| `agent-harness-task-memory` | not deployed | notify | ported, 1 rule |
| `outlook-mailbox-stalled` | not deployed | notify | ported, 1 rule |
| `outlook-message-parked-too-long` | not deployed | notify | ported, 2 rules |
| `outlook-graph-throttling` | not deployed | notify | ported, 2 rules |
| `outlook-token-failures` | not deployed | notify | ported, 2 rules |
| `outlook-reauthorization-spike` | not deployed | notify | ported, 2 rules |
| `outlook-persistence-errors` | not deployed | notify | ported, 2 rules |
| `apm-server-error-anomaly` | [23404594](https://us5.datadoghq.com/monitors/23404594) | notify | ported, 1 rule |
| `apm-internal-error-anomaly` | [23404595](https://us5.datadoghq.com/monitors/23404595) | notify | ported, 1 rule |
| `apm-consumer-error-anomaly` | [23404597](https://us5.datadoghq.com/monitors/23404597) | notify | ported, 1 rule |
| `apm-latency-anomaly` | [23404598](https://us5.datadoghq.com/monitors/23404598) | notify | ported, 1 rule |
| `error-logs-anomaly` | [23404596](https://us5.datadoghq.com/monitors/23404596) | notify | ported, 1 rule |
| `routine-suggestions-failures` | not deployed | notify | ported, 1 rule |
| `search-live-backlog` | not deployed | notify | ported, 2 rules |
| `search-email-backlog` | not deployed | notify | ported, 2 rules |
| `search-email-near-retention` | not deployed | notify | ported, 2 rules |
| `search-near-retention` | not deployed | notify | ported, 2 rules |
| `search-indexer-silent` | not deployed | notify | ported, 1 rule |
| `search-email-indexer-silent` | not deployed | notify | ported, 1 rule |
| `search-dropped-events` | not deployed | notify | ported, 1 rule |
| `search-offset-reset` | not deployed | notify | ported, 1 rule |
| `search-failed-bulk-items` | not deployed | notify | ported, 1 rule |
| `search-probe-late` | not deployed | notify | ported, 1 rule |
| `search-probe-unseen` | not deployed | notify | ported, 1 rule |
| `search-probe-prefix-unseen` | not deployed | notify | ported, 1 rule |
| `search-probe-failing` | not deployed | notify | ported, 1 rule |
| `storage-pool-wait` | not deployed | notify | ported, 2 rules |
| `macrodb-free-storage-forecast` | [23404619](https://us5.datadoghq.com/monitors/23404619) | notify | ported, 1 rule |
| `macrodb-primary-freeable-memory` | [23404625](https://us5.datadoghq.com/monitors/23404625) | notify | already a Grafana rule |
| `macrodb-replica-freeable-memory` | [23404615](https://us5.datadoghq.com/monitors/23404615) | notify | already a Grafana rule |
| `macrodb-swap` | [23404624](https://us5.datadoghq.com/monitors/23404624) | notify | already a Grafana rule |
| `macrodb-load` | [23404613](https://us5.datadoghq.com/monitors/23404613) | notify | already a Grafana rule |
| `macrodb-cpu` | [23404614](https://us5.datadoghq.com/monitors/23404614) | notify | already a Grafana rule |
| `macrodb-primary-connections` | [23404617](https://us5.datadoghq.com/monitors/23404617) | notify | already a Grafana rule |
| `macrodb-replica-connections` | [23404622](https://us5.datadoghq.com/monitors/23404622) | notify | already a Grafana rule |
| `macrodb-replica-lag` | [23404620](https://us5.datadoghq.com/monitors/23404620) | notify | already a Grafana rule |
| `macrodb-read-latency` | [23404618](https://us5.datadoghq.com/monitors/23404618) | notify | already a Grafana rule |
| `macrodb-io-credits` | not deployed | notify | already a Grafana rule |
| `macrodb-free-storage` | [23404616](https://us5.datadoghq.com/monitors/23404616) | notify | already a Grafana rule |
| `macrodb-blocked-connections` | [23404623](https://us5.datadoghq.com/monitors/23404623) | page | not ported |
| `macrodb-long-transactions` | [23404621](https://us5.datadoghq.com/monitors/23404621) | notify | ported, 2 rules |
| `dynamodb-write-capacity` | [16917541](https://us5.datadoghq.com/monitors/16917541) | notify | ported, 4 rules |
| `dynamodb-read-capacity` | [16917574](https://us5.datadoghq.com/monitors/16917574) | notify | ported, 4 rules |
| `opensearch-storage-low` | [21836655](https://us5.datadoghq.com/monitors/21836655) | notify | ported, 2 rules |
| `redis-memory-forecast` | [23404600](https://us5.datadoghq.com/monitors/23404600) | notify | ported, 1 rule |
| `redis-memory` | [23404601](https://us5.datadoghq.com/monitors/23404601) | notify | already a Grafana rule |
| `redis-evictions` | [23404599](https://us5.datadoghq.com/monitors/23404599) | notify | already a Grafana rule |
| `kafka-consumer-not-caught-up` | not deployed | notify | ported, 1 rule |
| `kafka-consumer-lag-high` | not deployed | notify | ported, 2 rules |
| `sqs-dlq-inflow` | [23404603](https://us5.datadoghq.com/monitors/23404603) | notify | ported, 2 rules |
| `sqs-email-backfill-age` | [23404611](https://us5.datadoghq.com/monitors/23404611) | notify | already a Grafana rule |
| `sqs-work-queue-age` | [23404605](https://us5.datadoghq.com/monitors/23404605) | notify | already a Grafana rule |
| `sqs-link-maintenance-age` | not deployed | notify | ported, 2 rules |
| `sqs-email-backfill-backlog-anomaly` | [23404602](https://us5.datadoghq.com/monitors/23404602) | notify | ported, 1 rule |

## `monitors/computers.ts`

Rule group `Datadog computers` (every 1m).

### `computer-billing-removal-abandoned-prod`

[PROD] Computers: billing item removal abandoned for {{computer_id.name}} · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-17d988283a01-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})billing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})item(?:[^a-z0-9_.]|[^a-z0-9_]{2,})removal(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-purchase-refund-abandoned-prod`

[PROD] Computers: purchase refund abandoned for {{computer_id.name}} · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-e3b51c4b8009-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-purchase-refund-unmatched-prod`

[PROD] Computers: no purchase found to refund for {{computer_id.name}} · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-97f742477089-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})found(?:[^a-z0-9_.]|[^a-z0-9_]{2,})no(?:[^a-z0-9_.]|[^a-z0-9_]{2,})paid(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-needs-operator-prod`

[PROD] Computers: {{computer_id.name}} needs an operator · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-50b200295225-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})needs(?:[^a-z0-9_.]|[^a-z0-9_]{2,})an(?:[^a-z0-9_.]|[^a-z0-9_]{2,})operator(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-agent-invite-undo-abandoned-prod`

[PROD] Computers: agent not taken back for {{computer_id.name}} · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-85f096e8d2b4-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)agent(?:[^a-z0-9_.]|[^a-z0-9_]{2,})invite(?:[^a-z0-9_.]|[^a-z0-9_]{2,})undo(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-billing-removal-abandoned-dev`

[DEV] Computers: billing item removal abandoned for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8c6a191970d6-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})billing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})item(?:[^a-z0-9_.]|[^a-z0-9_]{2,})removal(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-purchase-refund-abandoned-dev`

[DEV] Computers: purchase refund abandoned for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-d03642d943ce-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-purchase-refund-unmatched-dev`

[DEV] Computers: no purchase found to refund for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-7c08a86d3892-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})found(?:[^a-z0-9_.]|[^a-z0-9_]{2,})no(?:[^a-z0-9_.]|[^a-z0-9_]{2,})paid(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-agent-invite-undo-abandoned-dev`

[DEV] Computers: agent not taken back for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5c3822f8b830-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)agent(?:[^a-z0-9_.]|[^a-z0-9_]{2,})invite(?:[^a-z0-9_.]|[^a-z0-9_]{2,})undo(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-needs-operator-dev`

[DEV] Computers: {{computer_id.name}} needs an operator · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8cfebb0bf580-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="agent-harness-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})needs(?:[^a-z0-9_.]|[^a-z0-9_]{2,})an(?:[^a-z0-9_.]|[^a-z0-9_]{2,})operator(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

## `monitors/stripe-inbox.ts`

Rule groups `Datadog stripe-inbox` (every 1m), `Datadog stripe-inbox every 15m` (every 15m).

### `stripe-inbox-dead-letter-prod`

[PROD] Stripe inbox: {{consumer.name}} dead-lettered an event · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-614dae04bc76-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursor(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})lettered(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z]))|(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursors(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))"| detected_level="error" [30m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`. Validated on dev's logs, where the same query finds `personal_plan` dead cursors and `computers` backlog lines. Prod logs reach Loki when authentication-service's prod sending is turned on; until then this rule has no data.

### `stripe-inbox-backlog-prod`

[PROD] Stripe inbox: {{consumer.name}} is applying events late · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-65ae2dd3f88e-crit` (critical, > 5)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})backlog(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`. Validated on dev's logs, where the same query finds `personal_plan` dead cursors and `computers` backlog lines. Prod logs reach Loki when authentication-service's prod sending is turned on; until then this rule has no data.

### `stripe-inbox-dead-letter-dev`

[DEV] Stripe inbox: {{consumer.name}} dead-lettered an event · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-e2707c286ca3-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursor(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})lettered(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z]))|(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursors(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))"| detected_level="error" [30m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`, on dev's logs.

### `stripe-inbox-backlog-dev`

[DEV] Stripe inbox: {{consumer.name}} is applying events late · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-117feab292ec-crit` (critical, > 5)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})backlog(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`, on dev's logs.

### `stripe-audit-mismatch-prod`

[PROD] Stripe audit: {{kind.name}} mismatch · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5b923d77b029-crit` (critical, > 0), in `Datadog stripe-inbox every 15m`
- `lines`: instant query. Loki: `sum by (kind) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})audit(?:[^a-z0-9_.]|[^a-z0-9_]{2,})mismatch(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [1d]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `kind`, once authentication-service's prod logs reach Loki. It evaluates every 15 minutes, not every minute, because each evaluation reads a day of the service's logs.

### `stripe-audit-mismatch-dev`

[DEV] Stripe audit: {{kind.name}} mismatch · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-615c62189261-crit` (critical, > 0), in `Datadog stripe-inbox every 15m`
- `lines`: instant query. Loki: `sum by (kind) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})audit(?:[^a-z0-9_.]|[^a-z0-9_]{2,})mismatch(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [1d]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `kind`, on dev's logs. It evaluates every 15 minutes, not every minute, because each evaluation reads a day of the service's logs.

## `monitors/harness-presence.ts`

Rule group `Datadog harness-presence` (every 1m).

### `harness-presence-disagreement-prod`

[PROD] Harness presence: {{harness.name}} online but reported offline · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-0a4461b7c256-crit` (critical, > 5)
- `events`: instant query. Loki: `sum by (harness) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | telemetry_event="harness_presence_disagreement" [15m]))`
- Value: `$events`.
- Translation: Datadog's log query in Loki, per `harness`. Datadog searches every service; this reads cloud-storage-service, the only one that logs the event (crates/agents/harnesses' router, and in Datadog's last week). Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `harness-presence-disagreement-dev`

[DEV] Harness presence: {{harness.name}} online but reported offline · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-ef7f60973a36-crit` (critical, > 5)
- `events`: instant query. Loki: `sum by (harness) (count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="harness_presence_disagreement" [15m]))`
- Value: `$events`.
- Translation: Datadog's log query in Loki, per `harness`. Datadog searches every service; this reads cloud-storage-service, the only one that logs the event (crates/agents/harnesses' router, and in Datadog's last week).

## `monitors/whatsapp-session.ts`

Rule group `Datadog whatsapp-session` (every 1m).

### `whatsapp-session-unowned-accounts-prod`

[PROD] WhatsApp sessions: accounts without an owner · Datadog [23404559](https://us5.datadoghq.com/monitors/23404559) · notifies in Datadog

Comparison: None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-8ba3a3e6e7e9-crit` (critical, > 0)
- `unowned`: instant query. Loki: `min(min_over_time({service_name="whatsapp-session-service", deployment_environment="prod"} | telemetry_event="whatsapp_session_health" | unwrap accounts_unowned | __error__="" [10m]))`
- Value: `$unowned`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data.

### `whatsapp-session-reconnect-churn-prod`

[PROD] WhatsApp sessions: {{account_id.name}} reconnect churn · Datadog [23404557](https://us5.datadoghq.com/monitors/23404557) · notifies in Datadog

Comparison: None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-2907cb90587f-crit` (critical, > 10), `dd-2907cb90587f-warn` (warning, > 5)
- `reconnects`: instant query. Loki: `sum by (account_id) (count_over_time({service_name="whatsapp-session-service", deployment_environment="prod"} | telemetry_event="whatsapp_session_reconnect" [15m]))`
- Value: `$reconnects`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data.

### `whatsapp-session-unknown-sends-prod`

[PROD] WhatsApp sessions: sends with unknown outcome · Datadog [23404570](https://us5.datadoghq.com/monitors/23404570) · notifies in Datadog

Comparison: None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-fc377bd3ce48-crit` (critical, > 5), `dd-fc377bd3ce48-warn` (warning, > 0)
- `sends`: instant query. Loki: `sum(count_over_time({service_name="whatsapp-session-service", deployment_environment="prod"} | telemetry_event="whatsapp_send_outcome" | outcome="unknown" [15m]))`
- Value: `$sends`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data.

### `whatsapp-session-inbound-lag-prod`

[PROD] WhatsApp sessions: oldest unprocessed inbound event · Datadog [23404552](https://us5.datadoghq.com/monitors/23404552) · notifies in Datadog

Comparison: None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog triggered 5 times and warned 5 times in its last 15 days (2026-11-15 to 11-25).

- Rules: `dd-0ca71c977837-crit` (critical, > 300), `dd-0ca71c977837-warn` (warning, > 60)
- `seconds`: instant query. Loki: `max(max_over_time({service_name="whatsapp-session-service", deployment_environment="prod"} | telemetry_event="whatsapp_session_health" | unwrap oldest_unprocessed_inbound_seconds | __error__="" [10m]))`
- Value: `$seconds`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data.

### `whatsapp-session-drain-duration-prod`

[PROD] WhatsApp sessions: drain close to the stop timeout · Datadog [23404558](https://us5.datadoghq.com/monitors/23404558) · notifies in Datadog

Comparison: None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-a4bb9697862b-crit` (critical, > 100000), `dd-a4bb9697862b-warn` (warning, > 80000)
- `milliseconds`: instant query. Loki: `max(max_over_time({service_name="whatsapp-session-service", deployment_environment="prod"} | telemetry_event="whatsapp_session_drain" | unwrap drain_duration_ms | __error__="" [1h]))`
- Value: `$milliseconds`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data.

### `whatsapp-session-unowned-accounts-dev`

[DEV] WhatsApp sessions: accounts without an owner · Datadog [23404555](https://us5.datadoghq.com/monitors/23404555) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-06f86aaf3fc7-crit` (critical, > 0)
- `unowned`: instant query. Loki: `min(min_over_time({service_name="whatsapp-session-service", deployment_environment="dev"} | telemetry_event="whatsapp_session_health" | unwrap accounts_unowned | __error__="" [10m]))`
- Value: `$unowned`.
- Translation: Datadog's log query in Loki. Validated on dev's logs.

### `whatsapp-session-reconnect-churn-dev`

[DEV] WhatsApp sessions: {{account_id.name}} reconnect churn · Datadog [23404561](https://us5.datadoghq.com/monitors/23404561) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-7b406db71f25-crit` (critical, > 10), `dd-7b406db71f25-warn` (warning, > 5)
- `reconnects`: instant query. Loki: `sum by (account_id) (count_over_time({service_name="whatsapp-session-service", deployment_environment="dev"} | telemetry_event="whatsapp_session_reconnect" [15m]))`
- Value: `$reconnects`.
- Translation: Datadog's log query in Loki. Validated on dev's logs.

### `whatsapp-session-unknown-sends-dev`

[DEV] WhatsApp sessions: sends with unknown outcome · Datadog [23404562](https://us5.datadoghq.com/monitors/23404562) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-7007600d8082-crit` (critical, > 5), `dd-7007600d8082-warn` (warning, > 0)
- `sends`: instant query. Loki: `sum(count_over_time({service_name="whatsapp-session-service", deployment_environment="dev"} | telemetry_event="whatsapp_send_outcome" | outcome="unknown" [15m]))`
- Value: `$sends`.
- Translation: Datadog's log query in Loki. Validated on dev's logs.

### `whatsapp-session-inbound-lag-dev`

[DEV] WhatsApp sessions: oldest unprocessed inbound event · Datadog [23404560](https://us5.datadoghq.com/monitors/23404560) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-c8f91b11c6d7-crit` (critical, > 300), `dd-c8f91b11c6d7-warn` (warning, > 60)
- `seconds`: instant query. Loki: `max(max_over_time({service_name="whatsapp-session-service", deployment_environment="dev"} | telemetry_event="whatsapp_session_health" | unwrap oldest_unprocessed_inbound_seconds | __error__="" [10m]))`
- Value: `$seconds`.
- Translation: Datadog's log query in Loki. Validated on dev's logs.

### `whatsapp-session-drain-duration-dev`

[DEV] WhatsApp sessions: drain close to the stop timeout · Datadog [23404563](https://us5.datadoghq.com/monitors/23404563) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-20ba80c56de4-crit` (critical, > 100000), `dd-20ba80c56de4-warn` (warning, > 80000)
- `milliseconds`: instant query. Loki: `max(max_over_time({service_name="whatsapp-session-service", deployment_environment="dev"} | telemetry_event="whatsapp_session_drain" | unwrap drain_duration_ms | __error__="" [1h]))`
- Value: `$milliseconds`.
- Translation: Datadog's log query in Loki. Validated on dev's logs.

## `monitors/notification-retention.ts`

Rule group `Datadog notification-retention` (every 1m).

### `notification-consumer-backlog-prod`

[PROD] Notification consumer: application backlog high · Datadog [23404564](https://us5.datadoghq.com/monitors/23404564) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-f7d93c3d7736-crit` (critical, > 1000), `dd-f7d93c3d7736-warn` (warning, > 100)
- `backlog`: instant query. Loki: `sum by (consumer_instance) (sum_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | telemetry_event="notification_consumer_health" | consumer_health="healthy" | max_offset_backlog=~"[-+]?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?" | unwrap max_offset_backlog | __error__="" [5m])) / sum by (consumer_instance) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | telemetry_event="notification_consumer_health" | consumer_health="healthy" | max_offset_backlog=~"[-+]?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?" [5m]))`
- Value: `$backlog`.
- Translation: Datadog's log query in Loki, per `consumer_instance`. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `notification-consumer-health-prod`

[PROD] Notification consumer: telemetry stale or unavailable · Datadog [23404553](https://us5.datadoghq.com/monitors/23404553) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-122c0b820414-crit` (critical, > 0)
- `records`: instant query. Loki: `sum by (consumer_instance) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | telemetry_event="notification_consumer_health" | consumer_health=~"stale|unavailable|disconnected" [5m]))`
- Value: `$records`.
- Translation: Datadog's log query in Loki, per `consumer_instance`. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `notification-consumer-heartbeat-prod`

[PROD] Notification consumer: no telemetry · Datadog [23404567](https://us5.datadoghq.com/monitors/23404567) · sends nothing in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has been in Alert throughout in its last 15 days.

- Rules: `dd-da081783cfda-crit` (critical, < 1)
- `records`: instant query. Loki: `(sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | telemetry_event="notification_consumer_health" [5m])) or vector(0)) and on() (sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} [5m])) > 0)`
- Value: `$records`.
- Translation: Datadog's log query in Loki, where no record counts as 0 as it does in Datadog, but only while cloud-storage-service's prod logs reach Loki; without them the rule has no data instead of firing. Datadog's monitor has been in Alert throughout: prod's cloud-storage-service logs no consumer health records (none in Datadog's last week), so once its prod logs reach Loki this rule fires too, as Datadog's does.

### `notification-delete-publication-prod`

[PROD] Notification deletion: realtime publication failed · Datadog [23404554](https://us5.datadoghq.com/monitors/23404554) · notifies in Datadog

Comparison: None yet: prod's notification-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-d7872aaaf4fd-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum(count_over_time({service_name="notification-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})publish(?:[^a-z0-9_.]|[^a-z0-9_]{2,})notification(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delete(?:[^a-z0-9_.]|[^a-z0-9_]{2,})realtime(?:[^a-z0-9_.]|[^a-z0-9_]{2,})update(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [5m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Datadog searches every service; this reads notification-service, which runs the events listener that logs it (and the only one in Datadog's last week). Prod logs reach Loki when notification-service's prod sending is turned on; until then this rule has no data.

### `notification-consumer-backlog-dev`

[DEV] Notification consumer: application backlog high · Datadog [23404566](https://us5.datadoghq.com/monitors/23404566) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-8ad04059aa4a-crit` (critical, > 1000), `dd-8ad04059aa4a-warn` (warning, > 100)
- `backlog`: instant query. Loki: `sum by (consumer_instance) (sum_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="notification_consumer_health" | consumer_health="healthy" | max_offset_backlog=~"[-+]?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?" | unwrap max_offset_backlog | __error__="" [5m])) / sum by (consumer_instance) (count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="notification_consumer_health" | consumer_health="healthy" | max_offset_backlog=~"[-+]?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?" [5m]))`
- Value: `$backlog`.
- Translation: Datadog's log query in Loki, per `consumer_instance`. Validated on dev's logs.

### `notification-consumer-health-dev`

[DEV] Notification consumer: telemetry stale or unavailable · Datadog [23404568](https://us5.datadoghq.com/monitors/23404568) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-81ed73b190ef-crit` (critical, > 0)
- `records`: instant query. Loki: `sum by (consumer_instance) (count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="notification_consumer_health" | consumer_health=~"stale|unavailable|disconnected" [5m]))`
- Value: `$records`.
- Translation: Datadog's log query in Loki, per `consumer_instance`. Validated on dev's logs.

### `notification-consumer-heartbeat-dev`

[DEV] Notification consumer: no telemetry · Datadog [23404571](https://us5.datadoghq.com/monitors/23404571) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days).

- Rules: `dd-66616fa2e0ad-crit` (critical, < 1)
- `records`: instant query. Loki: `(sum(count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="notification_consumer_health" [5m])) or vector(0)) and on() (sum(count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} [5m])) > 0)`
- Value: `$records`.
- Translation: Datadog's log query in Loki, where no record counts as 0 as it does in Datadog, but only while cloud-storage-service's dev logs reach Loki; without them the rule has no data instead of firing.

### `notification-delete-publication-dev`

[DEV] Notification deletion: realtime publication failed · Datadog [23404565](https://us5.datadoghq.com/monitors/23404565) · sends nothing in Datadog

Comparison: Replay on dev's logs: both of Datadog's episodes in its last 15 days match to the minute (2026-11-22 08:37 to 08:42 and 11-25 03:38 to 03:43 UTC).

- Rules: `dd-a58d09bd9b96-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum(count_over_time({service_name="notification-service", deployment_environment="dev"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})publish(?:[^a-z0-9_.]|[^a-z0-9_]{2,})notification(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delete(?:[^a-z0-9_.]|[^a-z0-9_]{2,})realtime(?:[^a-z0-9_.]|[^a-z0-9_]{2,})update(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [5m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Datadog searches every service; this reads notification-service, which runs the events listener that logs it (and the only one in Datadog's last week).

### `notification-retention-telemetry-export`

Notification retention: trace flush failed · Datadog [23404556](https://us5.datadoghq.com/monitors/23404556) · notifies in Datadog

Not ported. notification_retention_handler is a Lambda: its logs go to CloudWatch Logs (and from there to Datadog), not to Loki. Grafana's CloudWatch datasource can query them with Logs Insights: its role may run queries on this Lambda's log groups (`grafanaLogGroups` in `infra/k8s/observability/aws/settings.nix`). The rule is still to be written.

## `monitors/calls.ts`

Rule group `Datadog calls` (every 1m).

### `native-call-push-failing`

[PROD] Native call pushes failing · Datadog [23404575](https://us5.datadoghq.com/monitors/23404575) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-57f04b8c1095-crit` (critical, >= 1)
- `failures`: instant query. Loki: `sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)voip(?:[^a-z0-9_.]|[^a-z0-9_]{2,})push(?:[^a-z0-9_.]|[^a-z0-9_]{2,})SNS(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delivery(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | error!~"(?s).*disabled.or.no.longer.exists.*" [1h]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.

## `monitors/oauth.ts`

Rule groups `Datadog oauth` (every 1m), `Datadog oauth every 5m` (every 5m).

### `oauth-linked-token-lookup-failing`

[PROD] OAuth linked-token lookup failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a73e88e8dd02-crit` (critical, >= 3)
- `failures`: instant query. Loki: `sum(count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})read(?:[^a-z0-9_.]|[^a-z0-9_]{2,})linked(?:[^a-z0-9_.]|[^a-z0-9_]{2,})GitHub(?:[^a-z0-9_.]|[^a-z0-9_]{2,})token(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | target=~"connectors.*" [15m]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki, on agent-harness-service, which runs the connectors crate. Prod logs reach Loki when agent-harness-service's prod sending is turned on; until then this rule has no data.

### `oauth-connection-flow-failing`

[PROD] OAuth connection flows failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-b419c45db36a-crit` (critical, >= 3), in `Datadog oauth every 5m`
- `failures`: instant query. Loki: `sum(count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)exchange_code_for_token(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z]))|(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)MCP(?:[^a-z0-9_.]|[^a-z0-9_]{2,})OAuth(?:[^a-z0-9_.]|[^a-z0-9_]{2,})provider(?:[^a-z0-9_.]|[^a-z0-9_]{2,})rejected(?:[^a-z0-9_.]|[^a-z0-9_]{2,})authorization(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z]))|(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)Pipedream(?:[^a-z0-9_.]|[^a-z0-9_]{2,})connect(?:[^a-z0-9_.]|[^a-z0-9_]{2,})flow(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | target=~"connectors.*" | error!~"(?s).*(access_denied|user_cancelled|user_canceled).*" | reason!~"(?s).*(access_denied|user_cancelled|user_canceled).*" [1h]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki, on agent-harness-service, which runs the connectors crate. It evaluates every five minutes, not every minute, because each evaluation reads an hour of the service's logs. Prod logs reach Loki when agent-harness-service's prod sending is turned on; until then this rule has no data.

### `oauth-client-credentials-rejected`

[PROD] OAuth app credentials rejected · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-f18b8c489640-crit` (critical, >= 1)
- `rejections`: instant query. Loki: `sum(count_over_time({service_name=~"agent-harness-service|authentication-service|calendar-service|contacts-service|email-service|email-service-pubsub-workers", deployment_environment="prod"} | detected_level=~"error|warn" | error=~"(?s).*(invalid_client|unauthorized_client|incorrect_client_credentials).*" or reason=~"(?s).*(invalid_client|unauthorized_client|incorrect_client_credentials).*" [15m]))`
- Value: `$rejections`.
- Translation: Datadog's log query in Loki, over the services that call OAuth providers with an app's credentials (agent-harness-service's connectors, sign-in, mail, calendar and contacts). Datadog searches every prod service; reading all of them every minute costs more than the alert is worth, and in Datadog's last 15 days only agent-harness-service logged a match. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

## `monitors/ai-editing.ts`

Rule group `Datadog ai-editing` (every 1m).

### `ai-editing-requests-failing`

[PROD] AI editing requests failing for callers · Datadog [22779855](https://us5.datadoghq.com/monitors/22779855) · notifies in Datadog

Comparison: None yet: the callers' prod logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-7af294ae5122-crit` (critical, > 25), `dd-7af294ae5122-warn` (warning, > 12)
- `failures`: instant query. Loki: `sum(count_over_time({service_name=~"document-cognition-service|cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)editing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})worker(?:[^a-z0-9_.]|[^a-z0-9_]{2,})returned(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z]))|(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)editing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})worker(?:[^a-z0-9_.]|[^a-z0-9_]{2,})request(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" [1h]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki, over both callers' logs. Prod logs reach Loki as each caller's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.

### `ai-editing-worker-errors`

[PROD] AI editing worker returning errors · Datadog [22779854](https://us5.datadoghq.com/monitors/22779854) · notifies in Datadog

Comparison: On development, the 7 days to 2026-11-30: 1510 served requests in the last day here and 1524 in Datadog, and no failed one in either. Datadog has no event for it in its last 15 days.

- Rules: `dd-731719ceade3-crit` (critical, > 50), `dd-731719ceade3-warn` (warning, > 20)
- `percent`: instant query, 1m late. Mimir: `100 * sum(increase(traces_spanmetrics_calls_total{deployment_environment="production", service="ai-editing-worker", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[1h])) / sum(increase(traces_spanmetrics_calls_total{deployment_environment="production", service="ai-editing-worker", span_kind="SPAN_KIND_SERVER"}[1h]))`
- Value: `$percent`.
- Translation: Failed served requests as a percentage of all of them over the hour, from the span metrics the cluster's trace sampler counts from every span (Datadog's `trace.http.server.request.errors` over `.hits`). An hour without requests, or with no failure since the sampler last restarted, has no value, which is OK. The worker's production spans don't reach the cluster yet; its development ones do.

## `monitors/logs.ts`

Rule group `Datadog logs` (every 1m).

### `macroai-error-logs`

[MACROAI] Increase in Error logs · Datadog [440085](https://us5.datadoghq.com/monitors/440085) · notifies in Datadog

Not ported. No stack in this repository deploys macroai-query-service, macroai-store-service or macroai-proxy-service, and none of them logged anything in Datadog's last 15 days: Datadog's monitor counts nothing.

### `macroapi-error-logs`

[MACROAPI] Increase in Error Logs · Datadog [440088](https://us5.datadoghq.com/monitors/440088) · notifies in Datadog

Not ported. macro-gql-service-prod is not deployed from this repository and sends its logs only to Datadog (263 error lines in Datadog's last 15 days, under 20 a day against a threshold of 50 in 5 minutes); none reach Loki. Port it if the service's logs reach the cluster.

### `dss-errors-dev`

[DEV] Increased number of errors for DSS · Datadog [1013923](https://us5.datadoghq.com/monitors/1013923) · sends nothing in Datadog

Comparison: Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: 29 of Datadog's 32 episodes match, each start and end within a minute but one critical start 5 minutes late (11-24 21:53), and every critical episode is among them. The 3 missed are warning-only episodes of 1 to 4 minutes (11-24 08:25, 11-25 17:36 and 17:38), where Loki counted 98 and 99 lines against Datadog's more than 100.

- Rules: `dd-f46eabd09e5d-crit` (critical, > 200), `dd-f46eabd09e5d-warn` (warning, > 100)
- `errors`: instant query. Loki: `sum(count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | detected_level="error" | error!~"(?s).*(JwtExpired|jwt.is.expired|jwt.expired).*" [5m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki, on dev's logs. It replaces the dev migration rules `dd-1013923-critical` and `dd-1013923-warning`, which matched the word `error` in the message rather than the record's level.

### `dss-errors-prod`

[PROD] Increased number of errors for DSS · Datadog [1062128](https://us5.datadoghq.com/monitors/1062128) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog triggered 53 times in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-569e5bef48ad-crit` (critical, > 800)
- `errors`: instant query. Loki: `sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} | detected_level="error" | error!~"(?s).*(JwtExpired|jwt.is.expired|jwt.expired).*" [5m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `error-logs-overall`

[PROD] Increase in Error Logs · Datadog [1067730](https://us5.datadoghq.com/monitors/1067730) · notifies in Datadog

Comparison: None yet: prod's email-service-pubsub-workers logs aren't in Loki. Datadog triggered once and warned 6 times in its last 15 days (2026-11-18 to 11-28).

- Rules: `dd-e935feb0c5b6-crit` (critical, > 25000), `dd-e935feb0c5b6-warn` (warning, > 10000)
- `errors`: instant query. Loki: `sum(count_over_time({service_name="email-service-pubsub-workers", deployment_environment="prod"} |~ "(?i)\\berror\\b" [5m]))`
- Value: `$errors`.
- Translation: Datadog counts lines with the word `error` from services whose Datadog name ends in `-prod`, less macroai-proxy-service-prod's. In Datadog's last week those were email-service-pubsub-workers-prod (1.4 million), two Lambdas whose logs stay in CloudWatch Logs (ws-api-gateway-authorizer-lambda-prod, 68 thousand; docx-unzip-lambda-prod, under a thousand) and macro-gql-service-prod (92, Datadog only); macroai-proxy-service-prod logged nothing. Services named without the suffix, as the newer ones are, never counted, except the document processor's (`service:document-processor* @env:prod`), whose services end in `-prod` in prod anyway, logged no line with `error` in Datadog's last 15 days and send no logs to Loki; this rule leaves it out. This reads email-service-pubsub-workers' prod logs, the only one of them that reaches Loki, once its prod sending is turned on; until then this rule has no data.

### `graphql-redis-connect`

[MACROAPI] GraphQL could not connect to Redis · Datadog [1082626](https://us5.datadoghq.com/monitors/1082626) · notifies in Datadog

Not ported. macro-gql-service-prod is not deployed from this repository and sends its logs only to Datadog, which has no such line in its last 15 days; none reach Loki. Port it if the service's logs reach the cluster.

### `high-channel-invites`

High Channel Invites · Datadog [1333499](https://us5.datadoghq.com/monitors/1333499) · notifies in Datadog

Not ported. notification-service no longer logs `processing message` with a `notification_event_type` or `sender_id` field: nothing in the code writes that line, and Datadog has none in its last 15 days, so Datadog's monitor counts nothing and stays OK. A Grafana rule would read nothing too. Counting invites per sender needs the code that sends them to log or count them with the sender, and a rule on that.

### `channel-invite-spam-dev`

[Channel Invites] [DEV] Potential Email Spam on Channel Invites · Datadog [4876245](https://us5.datadoghq.com/monitors/4876245) · sends nothing in Datadog

Not ported. notification-service no longer logs `processing message` with a `notification_event_type` or `sender_id` field: nothing in the code writes that line, and Datadog has none in its last 15 days, so Datadog's monitor counts nothing and stays OK. A Grafana rule would read nothing too. Counting invites per sender needs the code that sends them to log or count them with the sender, and a rule on that. The dev migration rules `dd-4876245-critical` and `dd-4876245-warning`, which read the same line in Loki, are deleted.

### `channel-invite-spam-prod`

[Channel Invites] [PROD] Potential Email Spam on Channel Invites · Datadog [4876618](https://us5.datadoghq.com/monitors/4876618) · notifies in Datadog

Not ported. notification-service no longer logs `processing message` with a `notification_event_type` or `sender_id` field: nothing in the code writes that line, and Datadog has none in its last 15 days, so Datadog's monitor counts nothing and stays OK. A Grafana rule would read nothing too. Counting invites per sender needs the code that sends them to log or count them with the sender, and a rule on that.

## `monitors/rds.ts`

Rule groups `Datadog rds` (every 1m), `Datadog rds every 5m` (every 5m).

### `rds-proxy-connections`

[PROD] Excessive concurrent connections in rds proxy · Datadog [1076524](https://us5.datadoghq.com/monitors/1076524) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: Grafana's rule errored on every evaluation until its metric math query got a statistic (Grafana refuses a CloudWatch query without one). Since that reached Grafana at 2026-11-28 00:04, state history records no Error or NoData state for it, and neither system has fired.

- Rules: `dd-808d1b622224-crit` (critical, > 500)
- `connections`: mean over 1h, 15m late. CloudWatch us-east-1: `SUM(SEARCH('Namespace="AWS/RDS" MetricName="DatabaseConnections" ProxyName="macrodb-proxy-prod" TargetGroup="default"', 'Sum', 60)) / DATAPOINT_COUNT(SEARCH('Namespace="AWS/RDS" MetricName="DatabaseConnections" ProxyName="macrodb-proxy-prod" TargetGroup="default"', 'Sum', 60))`
- Value: `$connections`.
- Translation: Datadog's `aws.rds.proxy.database_connections` is CloudWatch's per-minute Sum (not Average) of each of the proxy's target series (read-write role, read-only role, target), averaged across the ones that reported each minute (CloudWatch's `AVG` would count a gap as 0): about 54 when Datadog showed 54.08.

### `rds-high-cpu`

[PROD] RDS High CPU Utilization · Datadog [1062630](https://us5.datadoghq.com/monitors/1062630) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither, on either instance. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-806199e4c9a9-crit` (critical, >= 95), `dd-806199e4c9a9-warn` (warning, >= 80)
- `cpu`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS CPUUtilization {DBInstanceIdentifier=fusionauthdb-prod|macro-db-prod} Average` per minute
- Value: `$cpu`.
- Translation: Datadog's `name:*-prod` as the instances it matches today, fusionauthdb-prod and macro-db-prod; an instance added later needs adding here.

### `rds-connection-anomaly`

[AWS] RDS Anomaly in database connections · Datadog [6120237](https://us5.datadoghq.com/monitors/6120237) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-1c7d5f015a7e-crit` (critical, >= 2), in `Datadog rds every 5m`
- `recent`: min over 1h, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="DatabaseConnections" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="fusionauthdb-prod")', 'Average', 300)`
- `mean`: mean over 24h, ending 1h earlier, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="DatabaseConnections" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="fusionauthdb-prod")', 'Average', 300)`
- `square`: mean over 24h, ending 1h earlier, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="DatabaseConnections" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="fusionauthdb-prod")', 'Average', 300)^2`
- `peak`: max over 15m, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="DatabaseConnections" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="fusionauthdb-prod")', 'Average', 300)`
- Value: `($recent - $mean) / (($square - $mean * $mean + 1) ** 0.5)`; no data keeps the last state, and a missing series keeps its state for a day; it fires only while `($peak - $mean) / (($square - $mean * $mean + 1) ** 0.5)` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'basic', 2)` with 99% of its one-hour alert window above the band, as a band of 2 standard deviations around the mean of the day before the hour, which every five-minute point of the hour that has data must clear (Datadog's `requireFullWindow` is off too). Once firing, it resolves when no point of the last 15 minutes is outside the band, Datadog's 15-minute recovery window. `name:*-prod` is macro-db-prod and fusionauthdb-prod. Datadog's basic model follows a rolling window rather than a fixed day, so the two disagree near the band's edge.

### `macrodb-low-burst-balance`

[PROD] MacroDB Low Burst Balance · Datadog [1062636](https://us5.datadoghq.com/monitors/1062636) · notifies in Datadog

Not ported. macro-db-prod has no `BurstBalance` in CloudWatch (its storage type has no burst credits), so Datadog's monitor is in No Data and a rule would never have a value. `macrodb-io-credits` (`EBSIOBalance%`) covers the instance's I/O credits.

### `rds-low-freeable-memory`

Low freeable memory for {{database_instance.name}} · Datadog [16918778](https://us5.datadoghq.com/monitors/16918778) · notifies in Datadog

Comparison: Live from 2026-11-30 08:03 UTC, the rule's first hour: observability-grafana critical in both (174 MB free). Datadog is also in Alert for macro-connect-prod-db (1.1 GB free), under its older 2 GB threshold only, and this rule isn't.

#### us-east-1

- Rules: `dd-0032d8593878-crit` (critical, < 250000000), `dd-0032d8593878-warn` (warning, < 500000000)
- `freeable`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeableMemory {DBInstanceIdentifier=fusionauthdb-prod|macro-connect-prod-db|macro-db-prod|macro-db-prod-read-replica} Average` per minute
- Value: `$freeable`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Per instance, a rule per region, with the thresholds in `monitors/rds.ts` (250 MB, warning 500 MB). Datadog still runs the ones before https://github.com/macro-inc/macro/pull/9608 (2 GB, warning 3 GB), which the small instances are always under.

#### us-east-2

- Rules: `dd-c81519497ae6-crit` (critical, < 250000000), `dd-c81519497ae6-warn` (warning, < 500000000)
- `freeable`: mean over 1h, 15m late. CloudWatch us-east-2: `AWS/RDS FreeableMemory {DBInstanceIdentifier=observability-grafana} Average` per minute
- Value: `$freeable`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Per instance, a rule per region, with the thresholds in `monitors/rds.ts` (250 MB, warning 500 MB). Datadog still runs the ones before https://github.com/macro-inc/macro/pull/9608 (2 GB, warning 3 GB), which the small instances are always under.

### `rds-high-iops`

Database high iops for {{database_instance.name}} · Datadog [16918920](https://us5.datadoghq.com/monitors/16918920) · notifies in Datadog

Comparison: Live from 2026-11-30 08:03 UTC, the rule's first hour: macro-db-prod critical (13 thousand IOPS) and its read replica warning (9.4 thousand), as in Datadog (Alert since 06:38, Warn since 07:47).

#### us-east-1

- Rules: `dd-f5cc4d796d99-crit` (critical, > 10000), `dd-f5cc4d796d99-warn` (warning, > 9000)
- `write`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS WriteIOPS {DBInstanceIdentifier=fusionauthdb-prod|macro-connect-prod-db|macro-db-prod|macro-db-prod-read-replica} Average` per minute
- `read`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS ReadIOPS {DBInstanceIdentifier=fusionauthdb-prod|macro-connect-prod-db|macro-db-prod|macro-db-prod-read-replica} Average` per minute
- Value: `$write + $read`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Read and write IOPS per instance, each averaged over the hour, a rule per region. Datadog's `.as_rate()` changes nothing on a per-second gauge.

#### us-east-2

- Rules: `dd-404d3145a84c-crit` (critical, > 10000), `dd-404d3145a84c-warn` (warning, > 9000)
- `write`: mean over 1h, 15m late. CloudWatch us-east-2: `AWS/RDS WriteIOPS {DBInstanceIdentifier=observability-grafana} Average` per minute
- `read`: mean over 1h, 15m late. CloudWatch us-east-2: `AWS/RDS ReadIOPS {DBInstanceIdentifier=observability-grafana} Average` per minute
- Value: `$write + $read`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Read and write IOPS per instance, each averaged over the hour, a rule per region. Datadog's `.as_rate()` changes nothing on a per-second gauge.

### `rds-storage-utilization`

[AWS] RDS Storage utilization is high · Datadog [6120132](https://us5.datadoghq.com/monitors/6120132) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: macro-db-prod and its replica warned from 11-27 00:52 and 00:21 in Datadog and a minute later in Grafana, and were still warning at the end; the other six instances fired in neither. macro-db-dev grew from 50 to 100 GiB in five storage autoscaling steps on 11-26 and 11-27 (Datadog's `aws.rds.total_storage_space`), and Datadog warned for 3 to 5½ hours each time, ending 1 to 1¾ hours after the resize. A fixed size can't follow that: replayed with 100 GiB throughout, Grafana reads the instance fuller than it was, in warning or critical for 52 of the last 58 hours (19 of them critical) against Datadog's 23 in warning. Replayed dividing by Datadog's size at each hour instead, Grafana's five episodes start a minute after Datadog's, and the four that end inside the window end 2 to 4 minutes after; but Grafana reads critical for 38 to 61 minutes around each resize (known only to the hour), while the hour's average still holds free space from before it. macro-db-dev is now at 100 GiB, its autoscaling maximum, so its size here holds; macro-db-prod and both replicas can still grow past theirs. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: from the first evaluation Grafana warned on the same three instances as Datadog; macro-db-dev recovered at 00:02 in Grafana (still dividing by 90 GiB) and 00:09 in Datadog, and at 00:48 both warn on macro-db-prod and its replica.

#### fusionauth-db-dev

- Rules: `dd-7a8c9322574f-crit` (critical, > 90), `dd-7a8c9322574f-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=fusionauth-db-dev} Average` per minute
- Value: `100 - $free / (20 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (20 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### fusionauthdb-prod

- Rules: `dd-214ae4d129a8-crit` (critical, > 90), `dd-214ae4d129a8-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=fusionauthdb-prod} Average` per minute
- Value: `100 - $free / (50 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (50 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-connect-dev-db

- Rules: `dd-6e1656b084e4-crit` (critical, > 90), `dd-6e1656b084e4-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-connect-dev-db} Average` per minute
- Value: `100 - $free / (20 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (20 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-connect-prod-db

- Rules: `dd-76ac4511e529-crit` (critical, > 90), `dd-76ac4511e529-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-connect-prod-db} Average` per minute
- Value: `100 - $free / (20 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (20 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-db-dev

- Rules: `dd-a8efb4582845-crit` (critical, > 90), `dd-a8efb4582845-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-db-dev} Average` per minute
- Value: `100 - $free / (100 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (100 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-db-dev-read-replica

- Rules: `dd-424a1be15bdc-crit` (critical, > 90), `dd-424a1be15bdc-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-db-dev-read-replica} Average` per minute
- Value: `100 - $free / (50 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (50 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-db-prod

- Rules: `dd-470ac73bfc3e-crit` (critical, > 90), `dd-470ac73bfc3e-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-db-prod} Average` per minute
- Value: `100 - $free / (5000 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (5000 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### macro-db-prod-read-replica

- Rules: `dd-ad8ff8fc3872-crit` (critical, > 90), `dd-ad8ff8fc3872-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=macro-db-prod-read-replica} Average` per minute
- Value: `100 - $free / (5000 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (5000 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

#### observability-grafana

- Rules: `dd-c0512b015dbc-crit` (critical, > 90), `dd-c0512b015dbc-warn` (warning, > 85)
- `free`: mean over 1h, 15m late. CloudWatch us-east-2: `AWS/RDS FreeStorageSpace {DBInstanceIdentifier=observability-grafana} Average` per minute
- Value: `100 - $free / (20 * 1073741824) * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `{*} by {dbinstanceidentifier,engine}` as a rule per instance, with its allocated storage written in rds.nix (20 GiB): CloudWatch has free space but not the total. Storage autoscaling makes that number stale.

## `monitors/ses.ts`

Rule group `Datadog ses` (every 1m).

### `ses-complaint-rate`

[SES] Complaint Rate Increasing · Datadog [4178105](https://us5.datadoghq.com/monitors/4178105) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-5141d47ef5d2-crit` (critical, > 0.005)
- `ses`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/SES Reputation.ComplaintRate {} Average` per minute
- Value: `$ses`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The account's reputation metric, the only SES account Datadog reads: 0.0047 in both when compared.

### `ses-bounce-rate`

[SES] Bounce Rate Increasing · Datadog [1333601](https://us5.datadoghq.com/monitors/1333601) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: both start in the warning Datadog opened on 2026-11-10 21:15 UTC; Datadog ended it at 11-16 15:18 and Grafana a minute later, and neither fired again. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-8ddffa06f549-crit` (critical, > 0.05), `dd-8ddffa06f549-warn` (warning, > 0.03)
- `ses`: mean over 1h, 15m late. CloudWatch us-east-1: `AWS/SES Reputation.BounceRate {} Average` per minute
- Value: `$ses`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The account's reputation metric: 0.0247 here when Datadog showed 0.0246.

### `ses-high-email-sends`

[SES] HIGH EMAIL SENDS · Datadog [4757927](https://us5.datadoghq.com/monitors/4757927) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: Datadog warned twice on 11-20, at 22:29 for 3 minutes and at 22:36 for 7; Grafana warned a minute later each time, for the same lengths, and neither went critical. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-2ac9f2f73291-crit` (critical, > 250), `dd-2ac9f2f73291-warn` (warning, > 200)
- `ses`: sum over 1h, 15m late. CloudWatch us-east-1: `AWS/SES Send {} Sum` per minute
- Value: `$ses`.
- Translation: Sends summed over the hour, as Datadog's `sum(last_1h)` of per-minute sums (`aws.ses.send.sum`). Datadog groups by account, but has SES data from one, the account Grafana reads, and only in us-east-1; CloudWatch has no SES sends in us-east-2, us-west-2 or eu-west-1: 37 in both when compared.

## `monitors/cache.ts`

Rule group `Datadog cache` (every 1m).

### `macro-cache-available-memory-low`

[PROD] Macro Cache Available Memory Low · Datadog [1062487](https://us5.datadoghq.com/monitors/1062487) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: Grafana's rules errored on every evaluation until their metric math query got a statistic (Grafana refuses a CloudWatch query without one). Since that reached Grafana at 2026-11-28 00:04, state history records no Error or NoData state for them, and neither system has fired.

- Rules: `dd-aa7ed1a64641-crit` (critical, > 90), `dd-aa7ed1a64641-warn` (warning, > 80)
- `memory`: mean over 1h, 15m late. CloudWatch us-east-1: `SUM(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" (CacheClusterId="macro-cache-prod-001" OR CacheClusterId="macro-cache-prod-002")', 'Average', 60)) / DATAPOINT_COUNT(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" (CacheClusterId="macro-cache-prod-001" OR CacheClusterId="macro-cache-prod-002")', 'Average', 60))`
- Value: `$memory`.
- Translation: Datadog's `name:macro-cache-prod*` as the two nodes it matches today, averaged as Datadog's ungrouped `avg:` does, over the nodes that reported each minute (CloudWatch's `AVG` would count a gap as 0): 18.50 in both when compared. A node added later needs adding here.

### `cloud-storage-cache-high-cpu`

[PROD] Cloud Storage Cache High CPU Utilization · Datadog [1062685](https://us5.datadoghq.com/monitors/1062685) · notifies in Datadog

Not ported. Its MemoryDB cluster, cloud-storage-cache-memorydb-prod, no longer exists (no `AWS/MemoryDB` metrics in us-east-1), and Datadog's monitor is in No Data. The ElastiCache nodes are covered by `macro-cache-available-memory-low` and `redis-memory`.

### `cloud-storage-cache-low-memory`

[PROD] Cloud Storage Cache Low Available Memory · Datadog [1062687](https://us5.datadoghq.com/monitors/1062687) · notifies in Datadog

Not ported. Datadog's `aws.memorydb.*{*}` has no MemoryDB cluster left to read (no `AWS/MemoryDB` metrics in us-east-1), and its monitor is in No Data. ElastiCache memory is covered by `macro-cache-available-memory-low` and `redis-memory`.

## `monitors/graphql-soup.ts`

Rule group `Datadog graphql-soup` (every 1m).

### `graphql-soup-dss-5xx`

[PROD] GraphQL soup: cloud-storage-service target group 5xx · Datadog [23404593](https://us5.datadoghq.com/monitors/23404593) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: each of Datadog's 129 warning or critical episodes overlaps a Grafana one, which starts a median minute earlier and ends a minute later, 106 of them within 5 minutes at both ends; 115 of Grafana's 118 overlap a Datadog one, and the other 3 lasted 1 to 2 minutes. Same state (OK, warning, critical) in 98.3% of minutes. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-62f0debe358f-crit` (critical, > 25), `dd-62f0debe358f-warn` (warning, > 10)
- `errors`: sum over 15m. CloudWatch us-east-1: `AWS/ApplicationELB HTTPCode_Target_5XX_Count {LoadBalancer=app/prod-gateway-alb/8e99d35bdc70b1c9, TargetGroup=targetgroup/prod-cloud-storage-service-tg/efcc30d4d72a4d50} Sum` per minute
- Value: `$errors`.
- Translation: The target group's 5xx count on prod-gateway-alb, its only load balancer, summed over 15 minutes. No 5xx means no datapoints, which is OK.

### `graphql-soup-db-connections`

[PROD] GraphQL soup: macro-db-prod connections high · Datadog [23404592](https://us5.datadoghq.com/monitors/23404592) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: 66 of Datadog's 70 warning episodes overlap one of Grafana's 52, which runs some of Datadog's short flaps together; they start and end a median 0 minutes apart, 48 within 5 minutes at both ends. Grafana missed four Datadog flaps of 1 to 3 minutes (11-18 17:33, 11-19 01:01, 11-24 12:17 and 12:20), and every Grafana episode overlaps a Datadog one. Same state in 99.6% of minutes, critical in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-add1694e3413-crit` (critical, > 1400), `dd-add1694e3413-warn` (warning, > 1100)
- `connections`: mean over 15m. CloudWatch us-east-1: `AWS/RDS DatabaseConnections {DBInstanceIdentifier=macro-db-prod} Average` per minute
- Value: `$connections`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The same CloudWatch metric Datadog reads. Datadog sees it after its AWS crawl, minutes late, and has no evaluation delay, so its last minutes are often empty; Grafana reads CloudWatch directly.

### `graphql-soup-dss-cpu`

[PROD] GraphQL soup: cloud-storage-service CPU high · Datadog [23404584](https://us5.datadoghq.com/monitors/23404584) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-f00cd0de5171-crit` (critical, > 60), `dd-f00cd0de5171-warn` (warning, > 40)
- `cpu`: mean over 15m. CloudWatch us-east-1: `AWS/ECS CPUUtilization {ClusterName=cloud-storage-cluster-prod, ServiceName=cloud-storage-service-a05d5e6} Average` per minute
- Value: `$cpu`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The ECS service's CPU utilization averaged over 15 minutes. `cloud-storage-service*` is cloud-storage-service-a05d5e6, the only match in the cluster; a renamed service needs its name here.

### `graphql-soup-dss-memory`

[PROD] GraphQL soup: cloud-storage-service memory high · Datadog [23404579](https://us5.datadoghq.com/monitors/23404579) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-45db32a861de-crit` (critical, > 70), `dd-45db32a861de-warn` (warning, > 50)
- `memory`: mean over 15m. CloudWatch us-east-1: `AWS/ECS MemoryUtilization {ClusterName=cloud-storage-cluster-prod, ServiceName=cloud-storage-service-a05d5e6} Average` per minute
- Value: `$memory`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The ECS service's memory utilization averaged over 15 minutes, for cloud-storage-service-a05d5e6.

### `graphql-soup-dss-tasks`

[PROD] GraphQL soup: cloud-storage-service scaled out · Datadog [23404586](https://us5.datadoghq.com/monitors/23404586) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-7b40471539a0-crit` (critical, >= 10), `dd-7b40471539a0-warn` (warning, >= 9)
- `tasks`: max over 15m. CloudWatch us-east-1: `ECS/ContainerInsights RunningTaskCount {ClusterName=cloud-storage-cluster-prod, ServiceName=cloud-storage-service-a05d5e6} Average` per minute
- Value: `$tasks`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Container Insights' running task count, its highest minute in 15 minutes, as Datadog's `max(last_15m)` of `aws.ecs.service.running`.

### `graphql-soup-db-cpu`

[PROD] GraphQL soup: macro-db-prod CPU high · Datadog [23404585](https://us5.datadoghq.com/monitors/23404585) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-b927fd7a67ca-crit` (critical, > 70), `dd-b927fd7a67ca-warn` (warning, > 50)
- `cpu`: mean over 15m. CloudWatch us-east-1: `AWS/RDS CPUUtilization {DBInstanceIdentifier=macro-db-prod} Average` per minute
- Value: `$cpu`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: macro-db-prod's CPU utilization averaged over 15 minutes.

### `graphql-soup-alb-bytes`

[PROD] GraphQL soup: prod-gateway-alb processed bytes surge · Datadog [23404578](https://us5.datadoghq.com/monitors/23404578) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-8bcd81d22e0f-crit` (critical, > 8000000000), `dd-8bcd81d22e0f-warn` (warning, > 6000000000)
- `bytes`: sum over 15m. CloudWatch us-east-1: `AWS/ApplicationELB ProcessedBytes {LoadBalancer=app/prod-gateway-alb/8e99d35bdc70b1c9} Sum` per minute
- Value: `$bytes`.
- Translation: Bytes the load balancer processed in 15 minutes.

### `graphql-soup-alb-connections`

[PROD] GraphQL soup: prod-gateway-alb active connections high · Datadog [23404583](https://us5.datadoghq.com/monitors/23404583) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-9faf0b2728eb-crit` (critical, > 15000), `dd-9faf0b2728eb-warn` (warning, > 12000)
- `connections`: mean over 15m. CloudWatch us-east-1: `AWS/ApplicationELB ActiveConnectionCount {LoadBalancer=app/prod-gateway-alb/8e99d35bdc70b1c9} Sum` per minute
- Value: `$connections`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Active connections per minute (CloudWatch's Sum), averaged over 15 minutes. Datadog sums the load balancer's per-zone series, which add up to CloudWatch's load balancer series (6284 = 2168 + 2115 + 2001 when compared).

### `graphql-soup-resolver-error-logs`

[PROD] GraphQL soup: {{[@graphql.resource].name}} resolver error logs high · Datadog [23404573](https://us5.datadoghq.com/monitors/23404573) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog triggered 57 times and warned 172 times in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-82fa3bf33c03-crit` (critical, > 50), `dd-82fa3bf33c03-warn` (warning, > 20)
- `errors`: instant query. Loki: `sum by (graphql_resource) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)graphql(?:[^a-z0-9_.]|[^a-z0-9_]{2,})resolver(?:[^a-z0-9_.]|[^a-z0-9_]{2,})error(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [15m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki, per `graphql_resource` (Datadog's `@graphql.resource`). Validated on dev's logs, where the same query finds resolver errors by operation. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `graphql-soup-web-cache-logs`

[PROD] GraphQL soup: web-app graphql-cache error logs · Datadog [23404589](https://us5.datadoghq.com/monitors/23404589) · notifies in Datadog

Comparison: None yet: prod browsers' logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-2caa6f9b1f85-crit` (critical, > 150), `dd-2caa6f9b1f85-warn` (warning, > 75)
- `errors`: instant query. Loki: `sum(count_over_time({service_name="web-app"} |~ "(?i)(?:(?:^|[^a-z0-9_.]|(?:^|[^a-z])\\.)graphql(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cache(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z])))" | detected_level="error" [15m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki: the browser's logs in every environment, as Datadog's query has no `env`. Browsers send their logs to Loki only from development builds so far; prod browsers send to Datadog (330 matching lines in its last week). The rule reads `graphql-cache` as the two words in sequence with any separators between them but a lone dot (`graphql.cache` is one word to Datadog's tokenizer); whether Datadog also matches the words apart its last 15 days can't tell: no error line had them apart.

### `graphql-soup-latency-p50`

[PROD] GraphQL soup: median request latency high · Datadog [23404569](https://us5.datadoghq.com/monitors/23404569) · notifies in Datadog

Comparison: None yet: no series per endpoint. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-03df13bfbac3-crit` (critical, > 1), `dd-03df13bfbac3-warn` (warning, > 0.5)
- `seconds`: instant query. Mimir: `histogram_quantile(0.5, sum(increase(traces_spanmetrics_latency{deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="POST /dss/items/soup/graphql"}[30m])))`
- Value: `$seconds`.
- Translation: The median duration of POST /dss/items/soup/graphql over 30 minutes, from the span metrics' latency histogram, which is exponential (within a few percent; Datadog's percentiles are within 1%). The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.

### `graphql-soup-latency-p95`

[PROD] GraphQL soup: p95 request latency high · Datadog [23404581](https://us5.datadoghq.com/monitors/23404581) · notifies in Datadog

Comparison: None yet: no series per endpoint. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-fe3372925e28-crit` (critical, > 10), `dd-fe3372925e28-warn` (warning, > 8)
- `seconds`: instant query. Mimir: `histogram_quantile(0.95, sum(increase(traces_spanmetrics_latency{deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="POST /dss/items/soup/graphql"}[30m])))`
- Value: `$seconds`.
- Translation: The same at p95. The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.

### `graphql-soup-error-spans`

[PROD] GraphQL soup: request error spans high · Datadog [23404572](https://us5.datadoghq.com/monitors/23404572) · notifies in Datadog

Comparison: Not per endpoint yet. Over all of cloud-storage-service's served requests on dev, the day to 2026-11-30 07:00 UTC, the span metrics count 32450 failed and Datadog 32278. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-d21d564dba65-crit` (critical, > 40), `dd-d21d564dba65-warn` (warning, > 20)
- `errors`: instant query. Mimir: `sum(increase(traces_spanmetrics_calls_total{deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="POST /dss/items/soup/graphql", status_code="STATUS_CODE_ERROR"}[15m]))`
- Value: `$errors`.
- Translation: Failed POST /dss/items/soup/graphql server spans in 15 minutes (Datadog's `trace.http.server.request.errors`). The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.

### `graphql-soup-operation-errors`

[PROD] GraphQL soup: {{resource_name.name}} resolver errors high · Datadog [23404574](https://us5.datadoghq.com/monitors/23404574) · notifies in Datadog

Not ported. Datadog groups the `graphql.execute` span by its resource, the `resource.name` cloud-storage-service sets on it (`graphql.<type>.<operationName>`, unauthenticated callers as `graphql.<type>.unauthenticated`). The span metrics count an internal span by its span name (the `endpoint` of `traces_operations_*`), so every operation is one series, `graphql.execute`. Porting needs the trace sampler's `operation` (`infra/k8s/observability/cluster/modules/sampler/dimensions.nix`) to take a span's `resource.name` when it has one.

### `graphql-soup-operation-error-rate`

[PROD] GraphQL soup: {{resource_name.name}} error rate high · Datadog [23404582](https://us5.datadoghq.com/monitors/23404582) · notifies in Datadog

Not ported. Datadog groups the `graphql.execute` span by its resource, the `resource.name` cloud-storage-service sets on it (`graphql.<type>.<operationName>`, unauthenticated callers as `graphql.<type>.unauthenticated`). The span metrics count an internal span by its span name (the `endpoint` of `traces_operations_*`), so every operation is one series, `graphql.execute`. Porting needs the trace sampler's `operation` (`infra/k8s/observability/cluster/modules/sampler/dimensions.nix`) to take a span's `resource.name` when it has one.

### `graphql-soup-operation-latency-p95`

[PROD] GraphQL soup: {{resource_name.name}} p95 latency high · Datadog [23404587](https://us5.datadoghq.com/monitors/23404587) · notifies in Datadog

Not ported. Datadog groups the `graphql.execute` span by its resource, the `resource.name` cloud-storage-service sets on it (`graphql.<type>.<operationName>`, unauthenticated callers as `graphql.<type>.unauthenticated`). The span metrics count an internal span by its span name (the `endpoint` of `traces_operations_*`), so every operation is one series, `graphql.execute`. Porting needs the trace sampler's `operation` (`infra/k8s/observability/cluster/modules/sampler/dimensions.nix`) to take a span's `resource.name` when it has one.

### `graphql-soup-unauthenticated-mutations`

[PROD] GraphQL soup: unauthenticated mutations · Datadog [23404588](https://us5.datadoghq.com/monitors/23404588) · notifies in Datadog

Not ported. Datadog groups the `graphql.execute` span by its resource, the `resource.name` cloud-storage-service sets on it (`graphql.<type>.<operationName>`, unauthenticated callers as `graphql.<type>.unauthenticated`). The span metrics count an internal span by its span name (the `endpoint` of `traces_operations_*`), so every operation is one series, `graphql.execute`. Porting needs the trace sampler's `operation` (`infra/k8s/observability/cluster/modules/sampler/dimensions.nix`) to take a span's `resource.name` when it has one.

### `graphql-soup-request-volume`

[PROD] GraphQL soup: request volume surge · Datadog [23404577](https://us5.datadoghq.com/monitors/23404577) · notifies in Datadog

Comparison: None yet: no series per endpoint. Datadog triggered 3 times and warned 4 times in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-d31928940af2-crit` (critical, > 100000), `dd-d31928940af2-warn` (warning, > 75000)
- `requests`: instant query. Mimir: `sum(increase(traces_spanmetrics_calls_total{deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="POST /dss/items/soup/graphql"}[15m]))`
- Value: `$requests`; once firing, a rule resolves only when the value is no longer > 80000, or for warning > 60000, Datadog's recovery threshold.
- Translation: POST /dss/items/soup/graphql requests in 15 minutes (Datadog's `trace.http.server.request.hits`), resolving only once back past Datadog's recovery thresholds. While the critical rule holds between its threshold and its recovery threshold, the warning rule fires too, where Datadog shows critical alone. The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.

### `graphql-soup-websocket-surge`

[PROD] GraphQL soup: websocket upgrade surge · Datadog [23404580](https://us5.datadoghq.com/monitors/23404580) · notifies in Datadog

Comparison: None yet: no series per endpoint. Datadog triggered 123 times and warned 376 times in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-ad641053c4f1-crit` (critical, > 1800), `dd-ad641053c4f1-warn` (warning, > 1200)
- `upgrades`: instant query. Mimir: `sum(increase(traces_spanmetrics_calls_total{deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="GET /dss/items/soup/graphql/ws"}[15m]))`
- Value: `$upgrades`; once firing, a rule resolves only when the value is no longer > 1400, or for warning > 950, Datadog's recovery threshold.
- Translation: Websocket upgrades (GET /dss/items/soup/graphql/ws) in 15 minutes, resolving only once back past Datadog's recovery thresholds. While the critical rule holds between its threshold and its recovery threshold, the warning rule fires too, where Datadog shows critical alone. The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.

## `monitors/load-balancer.ts`

Rule groups `Datadog load-balancer` (every 1m), `Datadog load-balancer every 5m` (every 5m).

### `alb-low-healthy-hosts`

Application load balancer low healthy host count · Datadog [16891631](https://us5.datadoghq.com/monitors/16891631) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC, with SEARCH over 5-minute averages, since Metrics Insights reaches back only 3 hours: fired in neither, on any of the 27 load balancers in both regions. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: Grafana's rules errored on every evaluation until their Metrics Insights query got a statistic (Grafana refuses a CloudWatch query without one). Since that reached Grafana at 2026-11-28 00:04, state history records no Error or NoData state for them, and neither system has fired.

#### us-east-1

- Rules: `dd-9445d11877c5-crit` (critical, <= 0.25)
- `healthy`: mean over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT AVG(HealthyHostCount) FROM SCHEMA("AWS/ApplicationELB", AvailabilityZone, LoadBalancer, TargetGroup) GROUP BY LoadBalancer`
- Value: `abs($healthy)`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Healthy hosts per target group and zone, averaged per load balancer as Datadog does (1.57 for prod-gateway-alb in both when compared), for every load balancer in the region, dev too, as Datadog's `{*}`; a rule per region. The series label is the load balancer.

#### us-east-2

- Rules: `dd-31c39ec76c2f-crit` (critical, <= 0.25)
- `healthy`: mean over 1h, 15m late. CloudWatch Metrics Insights us-east-2: `SELECT AVG(HealthyHostCount) FROM SCHEMA("AWS/ApplicationELB", AvailabilityZone, LoadBalancer, TargetGroup) GROUP BY LoadBalancer`
- Value: `abs($healthy)`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Healthy hosts per target group and zone, averaged per load balancer as Datadog does (1.57 for prod-gateway-alb in both when compared), for every load balancer in the region, dev too, as Datadog's `{*}`; a rule per region. The series label is the load balancer.

### `alb-non-200-responses`

[PROD] Load Balancer Non-200 Responses · Datadog [1062605](https://us5.datadoghq.com/monitors/1062605) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: fired in neither, on any of the 12 load balancers. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

#### us-east-1

- Rules: `dd-053394bce620-crit` (critical, > 90), `dd-053394bce620-warn` (warning, > 60)
- `errors`: sum over 1h, 15m late. CloudWatch us-east-1: `AWS/ApplicationELB HTTPCode_ELB_5XX_Count {LoadBalancer=app/authentication-service-alb-prod/c238552e2c16f0e5|app/convert-service-alb-prod/48ced5a77f1728bc|app/document-processing-alb-prod/868781496a437fe3|app/fusionauth-alb-prod/a700e4b7eedde8bc|app/macro-compare-service-lb/1403c0c4572b1193|app/macro-connect-prod-alb-6b22a57/41074eb7b1361a9b|app/macro-convert-service-lb/6ea37176f7f205ca|app/macro-gql-service-lb-prod/56da482c282f5e77|app/prod-gateway-alb/8e99d35bdc70b1c9|app/pvgw-http-prod-c1f9698/a8ce0455a73fcc7b|app/static-file-service-alb-prod/1fb34755c33ec300} Sum` per minute
- `requests`: sum over 1h, 15m late. CloudWatch us-east-1: `AWS/ApplicationELB RequestCount {LoadBalancer=app/authentication-service-alb-prod/c238552e2c16f0e5|app/convert-service-alb-prod/48ced5a77f1728bc|app/document-processing-alb-prod/868781496a437fe3|app/fusionauth-alb-prod/a700e4b7eedde8bc|app/macro-compare-service-lb/1403c0c4572b1193|app/macro-connect-prod-alb-6b22a57/41074eb7b1361a9b|app/macro-convert-service-lb/6ea37176f7f205ca|app/macro-gql-service-lb-prod/56da482c282f5e77|app/prod-gateway-alb/8e99d35bdc70b1c9|app/pvgw-http-prod-c1f9698/a8ce0455a73fcc7b|app/static-file-service-alb-prod/1fb34755c33ec300} Sum` per minute
- Value: `$errors / $requests * 100`.
- Translation: The load balancer's own 5xx (not its targets') as a share of its requests over the hour, per load balancer: Datadog's prod set when this was written, a rule per region. A load balancer with no 5xx has no datapoints, which is OK.

#### us-east-2

- Rules: `dd-4a80a77cd96a-crit` (critical, > 90), `dd-4a80a77cd96a-warn` (warning, > 60)
- `errors`: sum over 1h, 15m late. CloudWatch us-east-2: `AWS/ApplicationELB HTTPCode_ELB_5XX_Count {LoadBalancer=app/observability-a77ca6f/fbcdce04c386aea2} Sum` per minute
- `requests`: sum over 1h, 15m late. CloudWatch us-east-2: `AWS/ApplicationELB RequestCount {LoadBalancer=app/observability-a77ca6f/fbcdce04c386aea2} Sum` per minute
- Value: `$errors / $requests * 100`.
- Translation: The load balancer's own 5xx (not its targets') as a share of its requests over the hour, per load balancer: Datadog's prod set when this was written, a rule per region. A load balancer with no 5xx has no datapoints, which is OK.

### `alb-high-response-time`

High average response time for alb {{loadbalancer.name}} · Datadog [16891718](https://us5.datadoghq.com/monitors/16891718) · notifies in Datadog

Comparison: Not compared yet.

#### us-east-1

- Rules: `dd-c377cbee37e8-crit` (critical, > 3), in `Datadog load-balancer every 5m`
- `seconds`: mean over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT AVG(TargetResponseTime) FROM SCHEMA("AWS/ApplicationELB", AvailabilityZone, LoadBalancer, TargetGroup) GROUP BY LoadBalancer`
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Target response time per load balancer, over its target groups and zones, averaged over the hour; every load balancer in the region, dev too, as Datadog's `{*}` less two it excludes by name, neither of which exists any more. A rule per region. Metrics Insights' AVG weighs each zone and target group by its requests; Datadog averages their averages, so a slow, quiet target group counts for less here.

#### us-east-2

- Rules: `dd-e35e582dc671-crit` (critical, > 3), in `Datadog load-balancer every 5m`
- `seconds`: mean over 1h, 15m late. CloudWatch Metrics Insights us-east-2: `SELECT AVG(TargetResponseTime) FROM SCHEMA("AWS/ApplicationELB", AvailabilityZone, LoadBalancer, TargetGroup) GROUP BY LoadBalancer`
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Target response time per load balancer, over its target groups and zones, averaged over the hour; every load balancer in the region, dev too, as Datadog's `{*}` less two it excludes by name, neither of which exists any more. A rule per region. Metrics Insights' AVG weighs each zone and target group by its requests; Datadog averages their averages, so a slow, quiet target group counts for less here.

## `monitors/compute.ts`

Rule group `Datadog compute` (every 1m).

### `lambda-error-count`

[PROD] Lambda Increased Error Count · Datadog [1065393](https://us5.datadoghq.com/monitors/1065393) · pages in Datadog

Comparison: Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: job-update-handler-lambda-prod warned 41 times in both, each episode overlapping one in the other and every Grafana episode starting and ending within a minute of Datadog's; the other 17 functions fired in neither, and neither went critical. Same state in 99.6% of minutes. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.

- Rules: `dd-9b47db78a838-crit` (critical, > 500), `dd-9b47db78a838-warn` (warning, > 100)
- `errors`: sum over 1h, 15m late. CloudWatch us-east-1: `AWS/Lambda Errors {FunctionName=call_recording_preview_handler-prod|dataloss_prevention_handler-prod|document-text-extractor-prod|document-upload-finalizer-lambda-prod|docx-unzip-lambda-prod|docx-upload-job-table-cleanup-lambda-prod|email_refresh_handler-prod|email_scheduled_handler-prod|job-submission-handler-lambda-prod|job-to-dpr-table-cleanup-lambda-prod|job-update-handler-lambda-prod|notification_retention_handler-prod|pdf-preprocess-lambda-prod|search_upload_handler-prod|sha-cleanup-trigger-prod|static-file-service-image-optimizer-prod|ws-connection-init-handler-lambda-prod|ws-ping-response-handler-prod} Sum` per minute
- Value: `$errors / 60`.
- Translation: Errors per function over the hour, divided by 60 as Datadog's `.as_rate()` of a `sum(last_1h)` comes out. The functions are Datadog's tag selection when this was written: a new prod function needs adding here.

### `document-text-extractor-prod`

[PROD] Document Text Extractor Failing · Datadog [1291765](https://us5.datadoghq.com/monitors/1291765) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-23c7b04474f1-crit` (critical, > 80), `dd-23c7b04474f1-warn` (warning, > 50)
- `errors`: sum over 4h, 15m late. CloudWatch us-east-1: `AWS/Lambda Errors {FunctionName=document-text-extractor-prod} Sum` per minute
- `invocations`: sum over 4h, 15m late. CloudWatch us-east-1: `AWS/Lambda Invocations {FunctionName=document-text-extractor-prod} Sum` per minute
- Value: `$errors / $invocations * 100`.
- Translation: Errors as a share of invocations over four hours. No invocations means no value, which is OK.

### `document-text-extractor-dev`

[DEV] Document Text Extractor Failing · Datadog [1291772](https://us5.datadoghq.com/monitors/1291772) · sends nothing in Datadog

Comparison: Not compared yet.

- Rules: `dd-134095a4f3b7-crit` (critical, > 80), `dd-134095a4f3b7-warn` (warning, > 50)
- `errors`: sum over 4h, 15m late. CloudWatch us-east-1: `AWS/Lambda Errors {FunctionName=document-text-extractor-dev} Sum` per minute
- `invocations`: sum over 4h, 15m late. CloudWatch us-east-1: `AWS/Lambda Invocations {FunctionName=document-text-extractor-dev} Sum` per minute
- Value: `$errors / $invocations * 100`.
- Translation: Errors as a share of invocations over four hours. No invocations means no value, which is OK.

### `ecs-high-cpu`

[PROD] High cpu usage across ECS Clusters · Datadog [1062688](https://us5.datadoghq.com/monitors/1062688) · notifies in Datadog

Comparison: Datadog, 2026-11-15 to 11-30: one warning, agent-harness-service-8410addf at 2026-11-18 18:57 to 18:58 UTC, as its new tasks started: Datadog's 10-second points reached 86.7, and its 5-minute average of a family seen for a minute is that minute. Container Insights' one-minute points of that family peaked at 40.9 then, so this rule doesn't warn there: it averages the start's minute out. Live: not yet run.

- Rules: `dd-e2d21ead5b32-crit` (critical, > 90), `dd-e2d21ead5b32-warn` (warning, > 80)
- `cpu`: mean over 5m. CloudWatch Metrics Insights us-east-1: `SELECT AVG(ContainerCpuUtilized) FROM SCHEMA("ECS/ContainerInsights", ClusterName, ContainerName, TaskDefinitionFamily) WHERE ClusterName = 'cloud-storage-cluster-prod' GROUP BY TaskDefinitionFamily`
- Value: `$cpu / 10.24`.
- Translation: Each task family's CPU, the mean over its tasks' containers (the service, the Datadog agent, the log router and, where Container Insights reports it, the Fargate supervisor) in percent of one vCPU, averaged over 5 minutes. Container Insights reports containers only in cloud-storage-cluster-prod: of Datadog's other two clusters, macro-cluster-prod runs one family (macro-gql-service, at most 10.6 in the 15 days to 2026-11-30) that this rule doesn't see, and macroai-cluster-prod-4cbe721 runs none. On 2026-11-30 06:40 UTC the families read within a point of Datadog's one-minute values (email-service-pubsub-workers 13.7 against 14.9, calendar-service 9.9 against 7.9 to 10.1).

## `monitors/rum.ts`

No rule group: none of its monitors listed here is ported.

### `web-app-source-errors-prod`

[PROD] Web-App Source Error · Datadog [1189349](https://us5.datadoghq.com/monitors/1189349) · pages in Datadog

Not ported. It counts distinct RUM views with source errors against all views, and nothing in Grafana records browser views: the web app's telemetry has no RUM equivalent there. Datadog has no data for it either (the monitor shows No Data).

### `web-app-errors-staging`

[STAGING] Web-App Increased Error Count · Datadog [1177082](https://us5.datadoghq.com/monitors/1177082) · sends nothing in Datadog

Not ported. It counts every browser error Datadog RUM collects on pages under staging.macro.com, which runs the production build. The web app's own telemetry in Loki has only the errors the app reports, with no page host to tell staging from production, and reaches the cluster from development builds only. Porting needs the browser's error records with their page host.

## `monitors/ai-providers.ts`

Rule groups `Datadog ai-providers` (every 1m), `Datadog ai-providers every 5m` (every 5m).

### `ai-provider-account-unavailable`

[PROD] AI provider account suspended or out of credit · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-78dcab57915d-crit` (critical, >= 1)
- `unavailable`: instant query. Mimir: `sum by (provider, reason) (sum_over_time(macro_ai_provider_account_unavailable{deployment_environment="prod"}[5m]))`
- Value: `$unavailable`.
- Translation: The derived metric `macro_ai_provider_account_unavailable`, computed from the same log lines. On dev's it finds fireworks `suspended` (29 in a five-minute window this week). Prod logs reach it when agent-harness-service's prod sending is turned on.

### `ai-editing-provider-account-unavailable`

[PROD] AI provider account suspended or out of credit for AI editing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-c7b0c4a89ed9-crit` (critical, >= 1)
- `refused`: instant query. Mimir: `sum by (provider, reason) (sum_over_time(macro_ai_editing_provider_account_unavailable{deployment_environment="production"}[5m]))`
- Value: `$refused`.
- Translation: The derived metric of the same `ai.provider_account_unavailable` spans, per provider and reason; the editing worker's prod environment is `production`. The worker's spans reach the cluster from local and load-test runs only (two series in the week to 2026-11-30, both local), so no data until its prod spans do.

### `ai-fireworks-spend-nearing-cap`

[PROD] Fireworks spend nearing its monthly cap · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-dcb26020dbf6-crit` (critical, >= 24.0), `dd-dcb26020dbf6-warn` (warning, >= 15.0), in `Datadog ai-providers every 5m`
- `usd`: instant query. Mimir: `sum_over_time((histogram_sum(sum(sum_over_time(macro_ai_usage_cost_usd{provider="fireworks"}[5m]))) and on () (month(vector(time() - 1)) == on () month(last_over_time(vector(time())[1m:1m] @ end()))))[31d:5m]) or vector(0)`
- Value: `$usd`.
- Translation: Datadog's `sum(current_1mo)` of the priced spend distribution, from the derived metric of the same `ai usage priced` log records: the sum of the costs logged since the 1st (UTC), every environment's, as the cap is per account. On 2026-11-30 Datadog had $7.95 this month for Fireworks ($7.84 of it prod), and here $0.02, as only dev and local logs reach the cluster; it reads prod's once agent-harness-service's prod logs do.

### `ai-fireworks-spend-reached-cap`

[PROD] Fireworks spend reached its monthly cap · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-472d43d4129e-crit` (critical, >= 30), in `Datadog ai-providers every 5m`
- `usd`: instant query. Mimir: `sum_over_time((histogram_sum(sum(sum_over_time(macro_ai_usage_cost_usd{provider="fireworks"}[5m]))) and on () (month(vector(time() - 1)) == on () month(last_over_time(vector(time())[1m:1m] @ end()))))[31d:5m]) or vector(0)`
- Value: `$usd`.
- Translation: Datadog's `sum(current_1mo)` of the priced spend distribution, from the derived metric of the same `ai usage priced` log records: the sum of the costs logged since the 1st (UTC), every environment's, as the cap is per account. On 2026-11-30 Datadog had $7.95 this month for Fireworks ($7.84 of it prod), and here $0.02, as only dev and local logs reach the cluster; it reads prod's once agent-harness-service's prod logs do.

## `monitors/agent-sessions.ts`

Rule group `Datadog agent-sessions` (every 1m).

### `agent-tool-failures`

[PROD] Agent session tool calls failing (%) · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-f48646bbbeeb-crit` (critical, > 20), `dd-f48646bbbeeb-warn` (warning, > 14)
- `failing`: instant query. Mimir: `100 * sum(sum_over_time(macro_agent_tool_errors{deployment_environment="prod"}[1h])) / sum(sum_over_time(macro_agent_tool_calls{deployment_environment="prod"}[1h]))`
- Value: `$failing`.
- Translation: Failed session tool calls as a percentage of all of them in an hour, from the derived metrics of the same `execute_tool` spans. An hour without a failure has no value, which is OK. No data until agent-harness-service's prod spans reach the cluster.

## `monitors/computer-capacity.ts`

Rule group `Datadog computer-capacity` (every 1m).

### `computer-fleet-capacity`

[PROD] Computer fleet nearly sold out · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-0d9576840571-crit` (critical, >= 85), `dd-0d9576840571-warn` (warning, >= 70)
- `sold`: instant query. Mimir: `avg_over_time((100 * max (computer_capacity_allocated{deployment_environment="prod", scope="fleet", resource="sold_units"}) / max (computer_capacity_total{deployment_environment="prod", scope="fleet", resource="sold_units"}))[15m:1m])`
- Value: `$sold`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Units computers hold as a percentage of the units the fleet can sell, averaged over 15 minutes at one-minute steps, from the gauges agent-harness-service's computer operator records. ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

### `computer-host-capacity`

[PROD] Computer host nearly sold out · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-0d3c88bd496c-crit` (critical, >= 85), `dd-0d3c88bd496c-warn` (warning, >= 70)
- `sold`: instant query. Mimir: `avg_over_time((100 * max by (host_id, host) (computer_capacity_allocated{deployment_environment="prod", scope="host", resource="sold_units"}) / max by (host_id, host) (computer_capacity_total{deployment_environment="prod", scope="host", resource="sold_units"}))[15m:1m])`
- Value: `$sold`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The same per host. ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

## `monitors/firecracker.ts`

Rule group `Datadog firecracker` (every 1m).

### `firecracker-golden-secret-refused`

[PROD] Firecracker golden secret scan refused · Datadog not deployed · pages in Datadog

Not ported. Reads the host agent's `firecracker_host.golden.builds` counter, which reaches only the host's Datadog agent. OTLP sent to the cluster's ingest would keep `host.name` and `deployment.environment` on `target_info`, not on the series, so the labels a rule needs depend on how the host sends them (its Alloy's `host` and `deployment_environment` external labels, as for the fleet dashboard, would do). Port it with that change.

### `firecracker-host-memory`

[PROD] Firecracker host memory above high watermark · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8e0cdaa55797-crit` (critical, > 1)
- `pressure`: instant query. Mimir: `avg_over_time((max by (host) (computer_host_memory_used_ratio{deployment_environment="prod"}) / min by (host) (computer_host_memory_high_watermark_ratio{deployment_environment="prod"}))[5m:1m])`
- Value: `$pressure`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Used over high-watermark memory per host, averaged over 5 minutes at one-minute steps, from the gauges agent-harness-service reports per host (`host` is the gauges' own attribute). ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

### `firecracker-host-unhealthy`

[PROD] Firecracker host agent unhealthy · Datadog not deployed · pages in Datadog

Not ported. Reads the host agent's `firecracker_host.ready` gauge, which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels. Datadog's query is the per-host minimum's maximum over 2 minutes, below 1, with a 5-minute no-data alert per host.

### `firecracker-golden-failures`

[PROD] Firecracker golden publication failed · Datadog not deployed · notifies in Datadog

Not ported. Reads the host agent's `firecracker_host.golden.builds` counter (`outcome:failed`), which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.

### `firecracker-reconcile-drift`

[PROD] Firecracker reconcile drift persists · Datadog not deployed · notifies in Datadog

Not ported. Reads the host agent's `firecracker_host.reconcile.drift` gauge, which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.

### `firecracker-restore-latency`

[PROD] Firecracker restore p95 slow · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5eac4b981905-crit` (critical, > 2), `dd-5eac4b981905-warn` (warning, > 1)
- `seconds`: instant query. Mimir: `avg_over_time(histogram_quantile(0.95, sum by (host, source) (sum_over_time(macro_firecracker_restore_duration_seconds{deployment_environment="prod"}[1m])))[10m:1m])`
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Restores from a golden image or a hibernation snapshot that succeeded, per host and source: each minute's p95 duration in seconds (Datadog divides its nanoseconds by 1e9), averaged over the minutes of the last 10 that had one. The derived metric reads the host agent's `firecracker_host.launch` spans, which reach the cluster's traces only once the host sends them there; no data until then. A p95 here is within a histogram bucket, Datadog's within 1%.

### `firecracker-create-failures`

[PROD] Firecracker create failures · Datadog not deployed · notifies in Datadog

Not ported. Reads the host agent's `firecracker_host.operation.failures` counter (`operation:create`), which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.

### `firecracker-hibernate-failures`

[PROD] Firecracker hibernate failures · Datadog not deployed · notifies in Datadog

Not ported. Reads the host agent's `firecracker_host.operation.failures` counter (`operation:hibernate`), which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.

### `firecracker-wake-failures`

[PROD] Firecracker wake failures · Datadog not deployed · notifies in Datadog

Not ported. Reads the host agent's `firecracker_host.operation.failures` counter (`operation:wake`), which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels.

## `monitors/harness-runtimes.ts`

Rule group `Datadog harness-runtimes` (every 1m).

### `agent-runtime-reattach-dials`

[PROD] Agent runtime reattaching in a loop · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog, and Datadog has no series of the metric for dev or prod in the week to 2026-11-30. On dev the same query peaked at 3 that week.

- Rules: `dd-98097ef090f6-crit` (critical, > 15)
- `dials`: instant query. Mimir: `sum by (harness) (sum_over_time(macro_agent_harness_runtime_reattach{deployment_environment="prod"}[15m]))`
- Value: `$dials`.
- Translation: Reattach spans per `harness` in 15 minutes, from the derived metric of the same spans. No data until agent-harness-service's prod spans and logs reach the cluster.

### `agent-runtime-reattach-sessions`

[PROD] Agent runtime reattaching too many sessions · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-25f81cbdd7bb-crit` (critical, > 500)
- `sessions`: instant query. Mimir: `histogram_sum(sum by (harness) (sum_over_time(macro_agent_harness_runtime_reattach_sessions{deployment_environment="prod"}[15m])))`
- Value: `$sessions`.
- Translation: Sessions the reattach spans of each `harness` carried, summed over 15 minutes (a distribution: its sum). No data until agent-harness-service's prod spans and logs reach the cluster.

### `agent-harness-runtime-starvation`

[PROD] Agent harness tokio runtime starving · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. Its metric, on dev, 2026-11-25 22:00 to 11-30 05:45 UTC: 239 warnings here against Datadog's 264, the same 15-minute windows non-empty until 11-27 23:00 and the busiest one 17 here, 19 there. Datadog's prod peak that week was 242 in 15 minutes, under the threshold.

- Rules: `dd-6b9a04e1b02a-crit` (critical, > 1000)
- `warnings`: instant query. Mimir: `sum(sum_over_time(macro_agent_harness_runtime_starvation{deployment_environment="prod"}[15m]))`
- Value: `$warnings`.
- Translation: Starvation warnings logged in 15 minutes, from the derived metric of the same log lines. No data until agent-harness-service's prod spans and logs reach the cluster.

### `agent-harness-task-memory`

[PROD] Agent harness task memory near its limit · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. Its query on Datadog, 2026-11-30 06:20 to 06:45 UTC, peaked at 24.9%: far from 75 in both.

- Rules: `dd-abf538bdd45f-crit` (critical, > 75)
- `used`: max over 15m. CloudWatch us-east-1: `SEARCH('{ECS/ContainerInsights,ClusterName,ContainerName,TaskDefinitionFamily,TaskId} MetricName="ContainerMemoryUtilized" ClusterName="cloud-storage-cluster-prod" ContainerName="service" TaskDefinitionFamily=agent-harness-service', 'Maximum', 60)`
- `limit`: max over 15m. CloudWatch us-east-1: `SEARCH('{ECS/ContainerInsights,ClusterName,ContainerName,TaskDefinitionFamily,TaskId} MetricName="ContainerMemoryReserved" ClusterName="cloud-storage-cluster-prod" ContainerName="service" TaskDefinitionFamily=agent-harness-service', 'Maximum', 60)`
- Value: `$used / $limit * 100`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The service container's memory as a percentage of its own, at its highest over 15 minutes, per task (`Series` is the task id, the end of Datadog's `task_arn`). Container Insights' `ContainerMemoryUtilized` is memory in use without the page cache, where Datadog reads RSS: on 2026-11-30 the two tasks read 23.7% and 17.9% here against Datadog's 24.9% and 17.0%. Every family of the service matches, so a deploy keeps its tasks covered.

## `monitors/outlook-sync.ts`

Rule group `Datadog outlook-sync` (every 1m).

### `outlook-mailbox-stalled`

[PROD] Outlook mailbox sync stalled · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. The same query on dev, 2026-11-26 to 11-30, and Datadog's on its dev metrics never rose above 0, for the same three mailboxes.

- Rules: `dd-2aa928dcb46e-crit` (critical, >= 1)
- `stalled`: instant query. Mimir: `min_over_time((clamp_max(histogram_avg(sum by (link_id) (sum_over_time(macro_outlook_mailbox_oldest_waiting_seconds{deployment_environment="prod", sync_active="true", needs_reauth="false"}[1m]))) / 300, 1) - clamp_max(histogram_avg(sum by (link_id) (sum_over_time(macro_outlook_mailbox_imported_5m{deployment_environment="prod", sync_active="true", needs_reauth="false"}[1m]))), 1))[10m:1m])`
- Value: `$stalled`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Per syncing mailbox, each minute's oldest waiting message over 5 minutes old (capped at 1) less whether it imported any in the last 5 minutes (capped at 1), at its lowest over the minutes of the last 10 that have a reading: 1 means every reading had a message waiting over 5 minutes and nothing imported. No data until email-service's prod logs and spans reach the cluster.

### `outlook-message-parked-too-long`

[PROD] Outlook message parked too long · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. The same query on dev, 2026-11-26 to 11-30, and Datadog's on its dev metrics never rose above 0, for the same three mailboxes.

- Rules: `dd-b396de001562-crit` (critical, > 1800), `dd-b396de001562-warn` (warning, > 900)
- `seconds`: instant query. Mimir: `max_over_time(histogram_avg(sum by (link_id) (sum_over_time(macro_outlook_mailbox_parked_until_max_seconds{deployment_environment="prod"}[1m])))[5m:1m])`
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Per mailbox, the longest a parked message still waits, at its highest of the last 5 minutes' readings. No data until email-service's prod logs and spans reach the cluster.

### `outlook-graph-throttling`

[PROD] Outlook Graph throttling mailbox sync · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-c1245281312a-crit` (critical, > 0.1), `dd-c1245281312a-warn` (warning, > 0.02)
- `share`: instant query. Mimir: `histogram_count(sum(sum_over_time(macro_outlook_graph_request_seconds{deployment_environment="prod", outlook_throttle_origin="graph"}[15m]))) / (histogram_count(sum(sum_over_time(macro_outlook_graph_request_seconds{deployment_environment="prod", outlook_throttle_origin!="gate"}[15m]))) + 100)`
- Value: `$share`.
- Translation: Graph requests Graph throttled in 15 minutes over those not held by the mailbox gate plus 100, as Datadog sums each count over the window before dividing. No throttled request means no value, which is OK. No data until email-service's prod logs and spans reach the cluster.

### `outlook-token-failures`

[PROD] Outlook token lookups failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog, which has no series of the metric. On dev the same query peaked at 0.0135 in the week to 2026-11-30, past the warning threshold.

- Rules: `dd-b06171b04665-crit` (critical, > 0.05), `dd-b06171b04665-warn` (warning, > 0.01)
- `share`: instant query. Mimir: `sum(sum_over_time(macro_outlook_token_acquire{deployment_environment="prod", outlook_outcome="unavailable"}[1h])) / (sum(sum_over_time(macro_outlook_token_acquire{deployment_environment="prod"}[1h])) + 100)`
- Value: `$share`.
- Translation: Token lookups that found no token in an hour over all of them plus 100. No failed lookup means no value, which is OK. No data until email-service's prod logs and spans reach the cluster.

### `outlook-reauthorization-spike`

[PROD] Outlook mailboxes newly needing reauthorization · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-bece1d661e7b-crit` (critical, > 3), `dd-bece1d661e7b-warn` (warning, > 1)
- `new`: instant query. Mimir: `(max_over_time(count(count by (link_id) (count_over_time(macro_outlook_mailbox_queued{deployment_environment="prod", needs_reauth="true"}[5m])))[10m:5m]) or vector(0)) - (max_over_time(count(count by (link_id) (count_over_time(macro_outlook_mailbox_queued{deployment_environment="prod", needs_reauth="true"}[5m])))[10m:5m] offset 1h) or vector(0))`
- Value: `$new`.
- Translation: Mailboxes needing reauthorization that reported health in a five-minute bucket, the most of the last 10 minutes' two buckets, less the same an hour earlier: Datadog's `change(max(last_10m),last_1h)` of `count_not_null`. No data until email-service's prod logs and spans reach the cluster.

### `outlook-persistence-errors`

[PROD] Outlook sync deferred on persistence errors · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-10a970d6d06b-crit` (critical, > 500), `dd-10a970d6d06b-warn` (warning, > 150)
- `deferred`: instant query. Mimir: `sum(sum_over_time(macro_outlook_sync{deployment_environment="prod", outlook_defer_reason="persistence"}[15m]))`
- Value: `$deferred`.
- Translation: Outlook sync spans deferred for a persistence error in 15 minutes. No data until email-service's prod logs and spans reach the cluster.

## `monitors/regressions.ts`

Rule group `Datadog regressions every 5m` (every 5m).

### `apm-server-error-anomaly`

[PROD] HTTP server errors abnormally high · Datadog [23404594](https://us5.datadoghq.com/monitors/23404594) · notifies in Datadog

Comparison: No prod series to compare yet; Datadog alerted 252 times across services in its last 15 days (2026-11-15 to 11-30). The counts agree: on dev, the day to 2026-11-30 07:00 UTC, 32450 failed server spans for cloud-storage-service here and 32278 in Datadog, 24872 and 24735 for authentication-service.

- Rules: `dd-e87574c53e84-crit` (critical, >= 3), in `Datadog regressions every 5m`
- `deviations`: instant query. Mimir: `(((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- `recovery`: instant query. Mimir: `((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- Value: `$deviations`; it fires only while `$recovery` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` on the count of failed server spans (Datadog's `trace.http.server.request.errors`) per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window. The span metrics count server spans of every protocol, where Datadog's counts HTTP ones. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod spans reach the cluster.

### `apm-internal-error-anomaly`

[PROD] Internal span errors abnormally high · Datadog [23404595](https://us5.datadoghq.com/monitors/23404595) · notifies in Datadog

Comparison: No prod series to compare yet; Datadog alerted 208 times across services in its last 15 days (2026-11-15 to 11-30). On dev, the day to 2026-11-30 07:00 UTC, 84245 failed internal spans for cloud-storage-service here against Datadog's 9483, as Datadog counts top-level spans only.

- Rules: `dd-41b7154859f6-crit` (critical, >= 3), in `Datadog regressions every 5m`
- `deviations`: instant query. Mimir: `(((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- `recovery`: instant query. Mimir: `((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_INTERNAL", status_code="STATUS_CODE_ERROR", service!="web-app"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- Value: `$deviations`; it fires only while `$recovery` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` on the count of failed internal spans (Datadog's `trace.Internal.errors`), web-app excepted per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window. Datadog computes trace metrics from a service's top-level spans only, so it counts an internal span when it starts the service's part of a trace (a job, a worker round); the span metrics count every failed internal span, nested ones too, so their counts run several times higher and the band follows them. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod spans reach the cluster.

### `apm-consumer-error-anomaly`

[PROD] Queue consumer errors abnormally high · Datadog [23404597](https://us5.datadoghq.com/monitors/23404597) · notifies in Datadog

Comparison: No prod series to compare yet; Datadog alerted once in its last 15 days (2026-11-15 to 11-30). On dev, the day to 2026-11-30 07:00 UTC, 210 failed consumer spans for agent-harness-service here and 215 in Datadog.

- Rules: `dd-64b302602d6f-crit` (critical, >= 3), in `Datadog regressions every 5m`
- `deviations`: instant query. Mimir: `(((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- `recovery`: instant query. Mimir: `((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (increase(traces_spanmetrics_calls_total{deployment_environment="prod", span_kind="SPAN_KIND_CONSUMER", status_code="STATUS_CODE_ERROR"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- Value: `$deviations`; it fires only while `$recovery` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` on the count of failed consumer spans (Datadog's `trace.Consumer.errors`) per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod spans reach the cluster.

### `apm-latency-anomaly`

[PROD] HTTP latency abnormally high · Datadog [23404598](https://us5.datadoghq.com/monitors/23404598) · notifies in Datadog

Comparison: No prod series to compare yet; Datadog alerted 64 times across the two services in its last 15 days (2026-11-15 to 11-30).

- Rules: `dd-ee78460db3b5-crit` (critical, >= 3), in `Datadog regressions every 5m`
- `deviations`: instant query. Mimir: `(((min_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[30m:5m]) and on (service) count_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[30m:5m]) >= 6) or on (service) (max_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[30m:5m]) * 0)) - on (service) avg_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[1d:5m] offset 30m)) / on (service) sqrt(clamp_min(avg_over_time((((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0)) ^ 2)[1d:5m] offset 30m) - on (service) avg_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[1d:5m] offset 30m) ^ 2, 0) + 0.000001)`
- `recovery`: instant query. Mimir: `(max_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[15m:5m]) - on (service) avg_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[1d:5m] offset 30m)) / on (service) sqrt(clamp_min(avg_over_time((((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0)) ^ 2)[1d:5m] offset 30m) - on (service) avg_over_time(((histogram_quantile(0.95, sum by (service) (increase(traces_spanmetrics_latency{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, service) (increase(traces_spanmetrics_latency_bucket{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}[5m]))) >= 0))[1d:5m] offset 30m) ^ 2, 0) + 0.000001)`
- Value: `$deviations`; no data keeps the last state, and a missing series keeps its state for a day; it fires only while `$recovery` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` on each five-minute p95 server span duration, for cloud-storage-service and authentication-service per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window. The p95 is interpolated within the span metrics' native histogram buckets (https://github.com/macro-inc/macro/pull/12451; before it, fixed buckets doubling from 2 ms to 16 s), where Datadog's is within 1%; the band is in seconds, its standard deviation at least 1 ms, so a flat day still has a band a few milliseconds wide. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod spans reach the cluster.

### `error-logs-anomaly`

[PROD] Error logs abnormally high · Datadog [23404596](https://us5.datadoghq.com/monitors/23404596) · notifies in Datadog

Comparison: Nothing to compare yet: Datadog's monitor was alerting on 2026-11-30 and the rule has no prod series. On dev's counts the same band fires when a quiet day turns busy, for as long as the day before stays quiet (cloud-storage-service 2026-11-28 21:42 to 11-29 00:27 UTC), and on 8 of dev's 13 services in the two days to 11-30.

- Rules: `dd-27218e292621-crit` (critical, >= 3), in `Datadog regressions every 5m`
- `deviations`: instant query. Mimir: `(((min_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) (((min_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[1d] offset 30m)) / 288) or on (service) (((min_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) and on (service) count_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) >= 6) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- `recovery`: instant query. Mimir: `((max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) - on (service) ((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0))) / on (service) sqrt(clamp_min(((sum_over_time(((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m]))) ^ 2)[1d:5m] offset 30m) / 288) or on (service) ((max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0)) - on (service) ((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[1d] offset 30m)) / 288) or on (service) ((max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[15m:5m]) or on (service) (max_over_time((sum by (service) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[5m])))[30m:5m]) * 0)) * 0)) ^ 2, 0) + 1)`
- Value: `$deviations`; it fires only while `$recovery` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` on the prod error log count per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window. `macro_logs_errors` is derived from the same log records (`status:error` as error level; `service` without the environment Datadog has in some names). Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod logs reach the cluster.

## `monitors/routine-suggestions.ts`

Rule group `Datadog routine-suggestions` (every 1m).

### `routine-suggestions-failures`

[PROD] Routine suggestion generations failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-0f20e03456ca-crit` (critical, > 0.1)
- `share`: instant query. Mimir: `sum(sum_over_time(macro_routine_suggestions_generation{deployment_environment="prod", outcome="failed"}[1h])) / (sum(sum_over_time(macro_routine_suggestions_generation{deployment_environment="prod", outcome!="cancelled"}[1h])) + 20)`
- Value: `$share`.
- Translation: Failed onboarding generations in an hour over those not cancelled plus 20, from the derived metric of agent-harness-service's `routine_suggestions.generated` log records. No failure means no value, which is OK. No data until agent-harness-service's prod logs reach the cluster; no environment logged a generation in the week to 2026-11-30.

## `monitors/search-freshness.ts`

Rule group `Datadog search-freshness` (every 1m).

### `search-live-backlog`

[PROD] Search indexing behind on live changes · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-13ad9e97e5bb-crit` (critical, > 60), `dd-13ad9e97e5bb-warn` (warning, > 30)
- `seconds`: min over 5m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=live} Maximum` per minute
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The live lane's oldest pending record, its per-minute maximum over tasks, at its lowest over 5 minutes. CloudWatch's reading has the lane only, not Datadog's `entity_type`, so one rule covers every live topic, as one alert. Its lowest of the per-minute worst is at least each entity type's lowest, so it fires whenever Datadog's rule would for an entity type; it also fires when no one entity type stays behind for the 5 minutes but some entity type is behind each minute, which Datadog's doesn't.

### `search-email-backlog`

[PROD] Search indexing of email far behind · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-9d0ce31f9ae5-crit` (critical, > 24), `dd-9d0ce31f9ae5-warn` (warning, > 6)
- `seconds`: min over 15m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=email} Maximum` per minute
- Value: `$seconds / 3600`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The email lane's oldest pending record in hours, its per-minute maximum over tasks, at its lowest over 15 minutes: Datadog's query on macro.email, whose only topic is the email lane.

### `search-email-near-retention`

[PROD] Search email backlog within a day of Kafka retention · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-f5b0f9dcd586-crit` (critical, > 6), `dd-f5b0f9dcd586-warn` (warning, > 5)
- `seconds`: max over 5m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=email} Maximum` per minute
- Value: `$seconds / 86400`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The email lane's oldest pending record in days, at its highest over 5 minutes, as Datadog's query on macro.email.

### `search-near-retention`

[PROD] Search backlog within a day of Kafka retention · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5ebe0c957177-crit` (critical, > 6), `dd-5ebe0c957177-warn` (warning, > 5)
- `seconds`: max over 5m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=live} Maximum` per minute
- Value: `$seconds / 86400`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The live lane's oldest pending record in days, at its highest over 5 minutes. CloudWatch's reading has the lane only, not Datadog's `topic`, so it fires as one alert when Datadog's worst topic would.

### `search-indexer-silent`

[PROD] Search indexer reports no live backlog readings · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-6a214dfee318-crit` (critical, < 1)
- `readings`: count over 10m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=live} Maximum` per minute
- Value: `$readings`; no data fires the critical rule.
- Translation: Datadog alerts on no data for 10 minutes (its threshold, below 0, never holds); this counts the lane's CloudWatch readings in 10 minutes and fires on none, or when CloudWatch returns no series. Every task publishes a reading for each lane it owns partitions in, so a stopped lane has none.

### `search-email-indexer-silent`

[PROD] Search indexer reports no email backlog readings · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-432a2b727f69-crit` (critical, < 1)
- `readings`: count over 10m. CloudWatch us-east-1: `Macro/SearchProcessing OldestPendingSeconds {Environment=prod, Lane=email} Maximum` per minute
- Value: `$readings`; no data fires the critical rule.
- Translation: Datadog alerts on no data for 10 minutes (its threshold, below 0, never holds); this counts the lane's CloudWatch readings in 10 minutes and fires on none, or when CloudWatch returns no series. Every task publishes a reading for each lane it owns partitions in, so a stopped lane has none.

### `search-dropped-events`

[PROD] Search events committed without reaching the index · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-edebff8a58f8-crit` (critical, > 0)
- `events`: instant query. Mimir: `sum by (entity_type) (sum_over_time((((search_index_dropped_events_total{deployment_environment="prod"} + 0) - last_over_time(search_index_dropped_events_total{deployment_environment="prod"}[1h] offset 1m) unless ignoring () ((min_over_time(search_index_dropped_events_total{deployment_environment="prod"}[1m]) < last_over_time(search_index_dropped_events_total{deployment_environment="prod"}[1h] offset 1m)) or resets(search_index_dropped_events_total{deployment_environment="prod"}[1m]) > 0)) or (search_index_dropped_events_total{deployment_environment="prod"} + 0))[15m:1m]))`
- Value: `$events`.
- Translation: The counter's events in 15 minutes per `entity_type`. No data until search-processing-service sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

### `search-offset-reset`

[PROD] Search indexer reset a Kafka position after an error · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a1bc62cc2ffb-crit` (critical, > 0)
- `resets`: instant query. Mimir: `sum by (topic) (sum_over_time((((kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"} + 0) - last_over_time(kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"}[1h] offset 1m) unless ignoring () ((min_over_time(kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"}[1m]) < last_over_time(kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"}[1h] offset 1m)) or resets(kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"}[1m]) > 0)) or (kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"} + 0))[10m:1m]))`
- Value: `$resets`.
- Translation: The counter's resets in 10 minutes per `topic`, from search-processing-service's consumers (every consumer records it; `job` is the service). No data until search-processing-service sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

### `search-failed-bulk-items`

[PROD] Search bulk index writes keep failing items · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a69aa8e6213c-crit` (critical, > 0)
- `items`: instant query, 7m late. Mimir: `min_over_time((sum by (entity_type, failure) (sum_over_time((((search_index_failed_bulk_items_total{deployment_environment="prod"} + 0) - last_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1h] offset 1m) unless ignoring () ((min_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1m]) < last_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1h] offset 1m)) or resets(search_index_failed_bulk_items_total{deployment_environment="prod"}[1m]) > 0)) or (search_index_failed_bulk_items_total{deployment_environment="prod"} + 0))[5m:1m])))[30m:5m]) and on (entity_type, failure) count_over_time((sum by (entity_type, failure) (sum_over_time((((search_index_failed_bulk_items_total{deployment_environment="prod"} + 0) - last_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1h] offset 1m) unless ignoring () ((min_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1m]) < last_over_time(search_index_failed_bulk_items_total{deployment_environment="prod"}[1h] offset 1m)) or resets(search_index_failed_bulk_items_total{deployment_environment="prod"}[1m]) > 0)) or (search_index_failed_bulk_items_total{deployment_environment="prod"} + 0))[5m:1m])))[30m:5m]) == 6`
- Value: `$items`.
- Translation: Failed items per five-minute bucket per `entity_type` and `failure`, at their fewest over the half hour, 7 minutes late as Datadog evaluates it. A bucket without a reading counts as none, as Datadog's `default_zero` does: a group needs all six. No data until search-processing-service sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

### `search-probe-late`

[PROD] Search shows changes late end to end · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-986c534ffd48-crit` (critical, >= 3)
- `rounds`: instant query. Mimir: `sum by (entity_type) (sum_over_time((((search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"} + 0) - last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"}[1h] offset 1m) unless ignoring () ((min_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"}[1m]) < last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"}[1h] offset 1m)) or resets(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"}[1m]) > 0)) or (search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="late"} + 0))[15m:1m]))`
- Value: `$rounds`.
- Translation: Late rotation rounds in 15 minutes per `entity_type`. No data until search-freshness-probe sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only. The probe doesn't run in prod yet either (`PROBE_RUNS_IN_PROD` in the Datadog source).

### `search-probe-unseen`

[PROD] Search never showed probe changes · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-f35ed92ef040-crit` (critical, >= 2)
- `rounds`: instant query. Mimir: `sum by (entity_type) (sum_over_time((((search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"} + 0) - last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"}[1h] offset 1m) unless ignoring () ((min_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"}[1m]) < last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"}[1h] offset 1m)) or resets(search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"}[1m]) > 0)) or (search_freshness_probe_rounds_total{deployment_environment="prod", operation!="crowded_prefix", outcome="unseen"} + 0))[30m:1m]))`
- Value: `$rounds`.
- Translation: Unseen rotation rounds in 30 minutes per `entity_type`. No data until search-freshness-probe sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only. The probe doesn't run in prod yet either (`PROBE_RUNS_IN_PROD` in the Datadog source).

### `search-probe-prefix-unseen`

[PROD] Search content prefix search drops matches · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a7680b413536-crit` (critical, >= 2)
- `rounds`: instant query. Mimir: `sum by (entity_type) (sum_over_time((((search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"} + 0) - last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"}[1h] offset 1m) unless ignoring () ((min_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"}[1m]) < last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"}[1h] offset 1m)) or resets(search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"}[1m]) > 0)) or (search_freshness_probe_rounds_total{deployment_environment="prod", operation="crowded_prefix", outcome="unseen"} + 0))[30m:1m]))`
- Value: `$rounds`.
- Translation: Unseen crowded-prefix rounds in 30 minutes per `entity_type`. No data until search-freshness-probe sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only. The probe doesn't run in prod yet either (`PROBE_RUNS_IN_PROD` in the Datadog source).

### `search-probe-failing`

[PROD] Search freshness probe cannot write or search · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a78334e624b4-crit` (critical, > 0.5)
- `share`: instant query. Mimir: `sum by (entity_type, operation) (sum_over_time((((search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"} + 0) - last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"}[1h] offset 1m) unless ignoring () ((min_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"}[1m]) < last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"}[1h] offset 1m)) or resets(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"}[1m]) > 0)) or (search_freshness_probe_rounds_total{deployment_environment="prod", outcome!~"seen|late|unseen|fixture_missing"} + 0))[15m:1m])) / sum by (entity_type, operation) (sum_over_time((((search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"} + 0) - last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"}[1h] offset 1m) unless ignoring () ((min_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"}[1m]) < last_over_time(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"}[1h] offset 1m)) or resets(search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"}[1m]) > 0)) or (search_freshness_probe_rounds_total{deployment_environment="prod", outcome!="fixture_missing"} + 0))[15m:1m]))`
- Value: `$share`.
- Translation: Failed rounds' share of the probed ones in 15 minutes per `entity_type` and `operation`. No data until search-freshness-probe sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only. The probe doesn't run in prod yet either (`PROBE_RUNS_IN_PROD` in the Datadog source).

## `monitors/storage-pool.ts`

Rule group `Datadog storage-pool` (every 1m).

### `storage-pool-wait`

[PROD] cloud-storage-service database pool waits long · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8549e8045d2b-crit` (critical, > 5), `dd-8549e8045d2b-warn` (warning, > 0.5)
- `seconds`: instant query. Mimir: `sum_over_time(((histogram_quantile(1, sum by (le, db_client_connection_pool_name) (((db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"} + 0) - last_over_time(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m) unless ignoring (le) ((min_over_time(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1m]) < last_over_time(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m)) or resets(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1m]) > 0 or (min_over_time(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1m]) < last_over_time(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m)) or resets(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1m]) > 0)) or (db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"} + 0))) >= 0) or (sum by (db_client_connection_pool_name) (((db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"} + 0) - last_over_time(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m) unless ignoring (le) ((min_over_time(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1m]) < last_over_time(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m)) or resets(db_client_connection_wait_time_seconds_bucket{deployment_environment="prod", job="cloud-storage-service"}[1m]) > 0 or (min_over_time(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1m]) < last_over_time(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1h] offset 1m)) or resets(db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"}[1m]) > 0)) or (db_client_connection_wait_time_seconds_count{deployment_environment="prod", job="cloud-storage-service"} + 0)) * 0))[10m:1m]) / 10`
- Value: `$seconds`.
- Translation: Each minute's longest wait for a database connection per pool, in seconds, averaged over 10 minutes with a minute without a wait as 0. The histogram has buckets, not Datadog's exact maximum, so a minute's longest wait reads as the top of its bucket (0.6 s reads as 1 s): both thresholds are bucket bounds, so a minute is above one exactly when Datadog's is, but the average comes out higher and can fire sooner. No data until cloud-storage-service sends its metrics to the cluster: ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.

## `monitors/macrodb.ts`

Rule groups `Datadog macrodb every 5m` (every 5m), `Datadog macrodb` (every 1m).

### `macrodb-free-storage-forecast`

[PROD] macro-db-prod free storage forecast to run low within a week · Datadog [23404619](https://us5.datadoghq.com/monitors/23404619) · notifies in Datadog

Comparison: Live from 2026-11-30 08:06 UTC, its first evaluations: both instances critical (the band's low edge within the week: 37 GB for macro-db-prod, 118 GB for its replica), as in Datadog, which has been in Alert on both since 11-27 07:16 UTC.

- Rules: `dd-b9093b523f81-crit` (critical, <= 500000000000), in `Datadog macrodb every 5m`
- `points`: count over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="FreeStorageSpace" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', 'Average', 3600), LINEAR)`
- `mean`: mean over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="FreeStorageSpace" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', 'Average', 3600), LINEAR)`
- `running`: mean over 168h. CloudWatch us-east-1: `RUNNING_SUM(FILL(SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="FreeStorageSpace" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', 'Average', 3600), LINEAR))`
- `square`: mean over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="FreeStorageSpace" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', 'Average', 3600), LINEAR)^2`
- `repeated`: count over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/RDS,DBInstanceIdentifier} MetricName="FreeStorageSpace" (DBInstanceIdentifier="macro-db-prod" OR DBInstanceIdentifier="macro-db-prod-read-replica")', 'Average', 3600), REPEAT)`
- Value: `$mean + (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * (($points - 1) / 2 + $repeated - $points + 168 * ((6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) < 0)) - abs($square - $mean * $mean - (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * ($points * $points - 1) / 12) ** 0.5`; no data keeps the last state, and a missing series keeps its state for a day; while `$points >= 2` is false the rule keeps its state.
- Translation: Datadog's linear forecast of each instance's hourly mean (its `min:` is across an instance's series, of which there is one, and its forecast rolls each hour up by the mean), a line fitted to the last week, at its lowest in the next week less one deviation, the low edge of Datadog's band. `macro-db-prod*` is the primary and its replica. The band is one standard deviation of the week's points around the line; Datadog doesn't document how it sizes its band, and its `model='default'` may also refit after a level shift, where this is a plain least-squares fit.

### `macrodb-primary-freeable-memory`

[PROD] macro-db-prod freeable memory low · Datadog [23404625](https://us5.datadoghq.com/monitors/23404625) · notifies in Datadog

Already a Grafana rule: `macrodb-primary-freeable-memory-crit`, `macrodb-primary-freeable-memory-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: macro-db-prod's `FreeableMemory` Average, averaged over 15 minutes, warning below 2 GB and critical below 1 GB. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-replica-freeable-memory`

[PROD] macro-db-prod-read-replica freeable memory low · Datadog [23404615](https://us5.datadoghq.com/monitors/23404615) · notifies in Datadog

Already a Grafana rule: `macrodb-replica-freeable-memory-crit`, `macrodb-replica-freeable-memory-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: The replica's `FreeableMemory` Average, averaged over 15 minutes, warning below 1.5 GB and critical below 750 MB. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-swap`

[PROD] macro-db-prod swapping · Datadog [23404624](https://us5.datadoghq.com/monitors/23404624) · notifies in Datadog

Already a Grafana rule: `macrodb-swap-crit`, `macrodb-swap-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `SwapUsage` Maximum, averaged over 15 minutes, warning above 2 GB and critical above 5 GB. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-load`

[PROD] macro-db-prod database load above vCPU count · Datadog [23404613](https://us5.datadoghq.com/monitors/23404613) · notifies in Datadog

Already a Grafana rule: `macrodb-load-crit`, `macrodb-load-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `DBLoadRelativeToNumVCPUs` Average, averaged over 15 minutes, warning above 2 and critical above 4. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-cpu`

[PROD] macro-db-prod CPU high · Datadog [23404614](https://us5.datadoghq.com/monitors/23404614) · notifies in Datadog

Already a Grafana rule: `macrodb-cpu-crit`, `macrodb-cpu-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `CPUUtilization` Average, averaged over 15 minutes, warning above 70 and critical above 85%. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-primary-connections`

[PROD] macro-db-prod connections high · Datadog [23404617](https://us5.datadoghq.com/monitors/23404617) · notifies in Datadog

Already a Grafana rule: `macrodb-primary-connections-crit`, `macrodb-primary-connections-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: macro-db-prod's `DatabaseConnections` Maximum, averaged over 10 minutes, warning above 1700 and critical above 2200. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-replica-connections`

[PROD] macro-db-prod-read-replica connections high · Datadog [23404622](https://us5.datadoghq.com/monitors/23404622) · notifies in Datadog

Already a Grafana rule: `macrodb-replica-connections-crit`, `macrodb-replica-connections-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: The replica's `DatabaseConnections` Maximum, averaged over 10 minutes, warning above 550 and critical above 700. It notifies, as Datadog's does.

### `macrodb-replica-lag`

[PROD] macro-db-prod-read-replica lagging · Datadog [23404620](https://us5.datadoghq.com/monitors/23404620) · notifies in Datadog

Already a Grafana rule: `macrodb-replica-lag-crit`, `macrodb-replica-lag-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: The replica's `ReplicaLag` Maximum, averaged over 10 minutes, warning above 60 and critical above 300 seconds. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-read-latency`

[PROD] macro-db-prod disk read latency high · Datadog [23404618](https://us5.datadoghq.com/monitors/23404618) · notifies in Datadog

Already a Grafana rule: `macrodb-read-latency-crit`, `macrodb-read-latency-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `ReadLatency` Average, averaged over 15 minutes, warning above 5 ms and critical above 10 ms. It notifies, as Datadog's does.

### `macrodb-io-credits`

[PROD] macro-db-prod instance I/O credits draining · Datadog not deployed · notifies in Datadog

Already a Grafana rule: `macrodb-io-credits-crit`, `macrodb-io-credits-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `EBSIOBalance%` Minimum, averaged over 15 minutes, warning below 70 and critical below 40%. Datadog has no monitor deployed for it yet. It notifies, as Datadog's does.

### `macrodb-free-storage`

[PROD] macro-db-prod free storage low · Datadog [23404616](https://us5.datadoghq.com/monitors/23404616) · notifies in Datadog

Already a Grafana rule: `macrodb-free-storage-crit`, `macrodb-free-storage-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: Each instance's `FreeStorageSpace` Minimum over the hour, warning below 1.5 TB and critical below 1 TB. Grafana takes the hour's lowest minute where Datadog averages the minute minima, so Grafana fires a little sooner. Grafana pages on critical; Datadog's copy only notifies.

### `macrodb-blocked-connections`

[PROD] macro-db-prod connections blocked on locks · Datadog [23404623](https://us5.datadoghq.com/monitors/23404623) · pages in Datadog

Not ported. Datadog Database Monitoring's blocked connections have no Grafana source yet. The Postgres collector (`nixos/database-collector/`) reads only the dev databases, and its exporter has no series for backends waiting on a lock (`pg_stat_activity_count` has no wait event). Porting needs a collector on macro-db-prod and its replica with a query counting `wait_event_type = 'Lock'` per instance.

### `macrodb-long-transactions`

[PROD] macro-db-prod long-running transaction · Datadog [23404621](https://us5.datadoghq.com/monitors/23404621) · notifies in Datadog

Comparison: Nothing to compare yet: no prod series. Datadog has no series for dev; on macro-db-dev the same reading passed the 300 s warning twice in the week to 2026-11-30 (480 s at 11-23 22:16 and 858 s at 11-24 02:11 UTC) and never the 1500 s critical.

- Rules: `dd-298f1b7625a8-crit` (critical, > 1500), `dd-298f1b7625a8-warn` (warning, > 300)
- `seconds`: instant query. Mimir: `min_over_time(max by (db_instance) (pg_stat_activity_max_tx_duration{db_instance=~"macro-db-prod.*"})[5m:1m])`
- Value: `$seconds`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The oldest open transaction per instance, in seconds, from the Postgres collector's `pg_stat_activity_max_tx_duration` (`now() - xact_start` over every backend, as Datadog's `xact_start_age`), its lowest one-minute reading in 5 minutes. Datadog's `host:macro-db-prod*` is the primary and its read replica. The collector (`nixos/database-collector/`) reads only the dev databases today, so no data until it reads macro-db-prod and its replica.

## `monitors/dynamodb.ts`

Rule group `Datadog dynamodb every 5m` (every 5m).

### `dynamodb-write-capacity`

Dynamodb ConsumedWriteCapacityUnits High for {{tablename.name}} · Datadog [16917541](https://us5.datadoghq.com/monitors/16917541) · notifies in Datadog

Comparison: Not compared yet.

#### tables with an index

- Rules: `dd-6bcb5d3b9d1e-crit` (critical, > 500), `dd-6bcb5d3b9d1e-warn` (warning, > 300), in `Datadog dynamodb every 5m`
- `tables`: sum over 1h, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/DynamoDB,TableName} MetricName="ConsumedWriteCapacityUnits" (TableName="bulk-upload-dev" OR TableName="bulk-upload-prod" OR TableName="bulk-upload-test" OR TableName="config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5" OR TableName="connection-gateway-table-dev-f2b369a" OR TableName="connection-gateway-table-local" OR TableName="connection-gateway-table-prod-b7d67f7" OR TableName="frecency" OR TableName="frecency-dev" OR TableName="frecency-prod" OR TableName="gitai-service-index-dev" OR TableName="job-submission-table-dev" OR TableName="job-submission-table-prod" OR TableName="macroai-llm-table-dev-efb3e6f" OR TableName="macroai-llm-table-prod-c64876d" OR TableName="static-file-metadata-dev" OR TableName="static-file-metadata-prod")', 'Sum', 60)`
- `indexes`: sum over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT SUM(ConsumedWriteCapacityUnits) FROM SCHEMA("AWS/DynamoDB", TableName, GlobalSecondaryIndexName) GROUP BY TableName`
- Value: `($tables + $indexes) / 2 / 3600`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Write capacity units consumed per second over the hour, per table listed in dynamodb.nix with an index: Datadog averages a table's series with its indexes', so these read (table + indexes) / 2. CloudWatch's minute sums over the hour / 3600 give Datadog's per-second units. A listed table that loses its index has no `indexes` series and drops out of both parts until the list is updated (an index reports every minute, zeros included, while it exists); one that gains another is still divided by 2, above Datadog's value, until its count is updated.

#### tables without an index

- Rules: `dd-2ca716559461-crit` (critical, > 500), `dd-2ca716559461-warn` (warning, > 300), in `Datadog dynamodb every 5m`
- `tables`: sum over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT SUM(ConsumedWriteCapacityUnits) FROM SCHEMA("AWS/DynamoDB", TableName) WHERE TableName != 'bulk-upload-dev' AND TableName != 'bulk-upload-prod' AND TableName != 'bulk-upload-test' AND TableName != 'config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5' AND TableName != 'connection-gateway-table-dev-f2b369a' AND TableName != 'connection-gateway-table-local' AND TableName != 'connection-gateway-table-prod-b7d67f7' AND TableName != 'frecency' AND TableName != 'frecency-dev' AND TableName != 'frecency-prod' AND TableName != 'gitai-service-index-dev' AND TableName != 'job-submission-table-dev' AND TableName != 'job-submission-table-prod' AND TableName != 'macroai-llm-table-dev-efb3e6f' AND TableName != 'macroai-llm-table-prod-c64876d' AND TableName != 'static-file-metadata-dev' AND TableName != 'static-file-metadata-prod' GROUP BY TableName`
- Value: `$tables / 3600`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Write capacity units consumed per second over the hour, per table not listed in dynamodb.nix as having an index, every other table as Datadog's `{*}`. A table that gains an index reads its own series alone here, not Datadog's average of it with the index, until it is listed; the two parts never both hold a table.

### `dynamodb-read-capacity`

Dynamodb ConsumedReadCapacityUnits High for {{tablename.name}} · Datadog [16917574](https://us5.datadoghq.com/monitors/16917574) · notifies in Datadog

Comparison: Not compared yet.

#### tables with an index

- Rules: `dd-c681d1072055-crit` (critical, > 60), `dd-c681d1072055-warn` (warning, > 40), in `Datadog dynamodb every 5m`
- `tables`: sum over 1h, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/DynamoDB,TableName} MetricName="ConsumedReadCapacityUnits" (TableName="bulk-upload-dev" OR TableName="bulk-upload-prod" OR TableName="bulk-upload-test" OR TableName="config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5" OR TableName="connection-gateway-table-dev-f2b369a" OR TableName="connection-gateway-table-local" OR TableName="connection-gateway-table-prod-b7d67f7" OR TableName="frecency" OR TableName="frecency-dev" OR TableName="frecency-prod" OR TableName="gitai-service-index-dev" OR TableName="job-submission-table-dev" OR TableName="job-submission-table-prod" OR TableName="macroai-llm-table-dev-efb3e6f" OR TableName="macroai-llm-table-prod-c64876d" OR TableName="static-file-metadata-dev" OR TableName="static-file-metadata-prod")', 'Sum', 60)`
- `indexes`: sum over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT SUM(ConsumedReadCapacityUnits) FROM SCHEMA("AWS/DynamoDB", TableName, GlobalSecondaryIndexName) GROUP BY TableName`
- Value: `($tables + $indexes) / 2 / 3600`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Read capacity units consumed per second over the hour, per table listed in dynamodb.nix with an index: Datadog averages a table's series with its indexes', so these read (table + indexes) / 2. CloudWatch's minute sums over the hour / 3600 give Datadog's per-second units. A listed table that loses its index has no `indexes` series and drops out of both parts until the list is updated (an index reports every minute, zeros included, while it exists); one that gains another is still divided by 2, above Datadog's value, until its count is updated.

#### tables without an index

- Rules: `dd-a52635df28cf-crit` (critical, > 60), `dd-a52635df28cf-warn` (warning, > 40), in `Datadog dynamodb every 5m`
- `tables`: sum over 1h, 15m late. CloudWatch Metrics Insights us-east-1: `SELECT SUM(ConsumedReadCapacityUnits) FROM SCHEMA("AWS/DynamoDB", TableName) WHERE TableName != 'bulk-upload-dev' AND TableName != 'bulk-upload-prod' AND TableName != 'bulk-upload-test' AND TableName != 'config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5' AND TableName != 'connection-gateway-table-dev-f2b369a' AND TableName != 'connection-gateway-table-local' AND TableName != 'connection-gateway-table-prod-b7d67f7' AND TableName != 'frecency' AND TableName != 'frecency-dev' AND TableName != 'frecency-prod' AND TableName != 'gitai-service-index-dev' AND TableName != 'job-submission-table-dev' AND TableName != 'job-submission-table-prod' AND TableName != 'macroai-llm-table-dev-efb3e6f' AND TableName != 'macroai-llm-table-prod-c64876d' AND TableName != 'static-file-metadata-dev' AND TableName != 'static-file-metadata-prod' GROUP BY TableName`
- Value: `$tables / 3600`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Read capacity units consumed per second over the hour, per table not listed in dynamodb.nix as having an index, every other table as Datadog's `{*}`. A table that gains an index reads its own series alone here, not Datadog's average of it with the index, until it is listed; the two parts never both hold a table.

## `monitors/opensearch.ts`

Rule group `Datadog opensearch` (every 1m).

### `opensearch-storage-low`

[AWS] Opensearch Storage Decreasing · Datadog [21836655](https://us5.datadoghq.com/monitors/21836655) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-0983ad0985ea-crit` (critical, < 10000), `dd-0983ad0985ea-warn` (warning, < 20000)
- `free`: mean over 1h, 15m late. CloudWatch us-east-1: `SEARCH('{AWS/ES,ClientId,DomainName} MetricName="FreeStorageSpace" (DomainName="macro-opensearch-prod" OR DomainName="macro-opensearch-dev")', 'Minimum', 60)`
- Value: `$free`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Datadog's `by {environment}` as the two domains in us-east-1, dev and prod, each a series labelled with its domain. Free space is in MB.

## `monitors/redis.ts`

Rule group `Datadog redis every 5m` (every 5m).

### `redis-memory-forecast`

[PROD] Redis memory forecast to fill within three days · Datadog [23404600](https://us5.datadoghq.com/monitors/23404600) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-72030c142377-crit` (critical, >= 95), in `Datadog redis every 5m`
- `points`: count over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" CacheClusterId=prod', 'Average', 3600), LINEAR)`
- `mean`: mean over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" CacheClusterId=prod', 'Average', 3600), LINEAR)`
- `running`: mean over 168h. CloudWatch us-east-1: `RUNNING_SUM(FILL(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" CacheClusterId=prod', 'Average', 3600), LINEAR))`
- `square`: mean over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" CacheClusterId=prod', 'Average', 3600), LINEAR)^2`
- `repeated`: count over 168h. CloudWatch us-east-1: `FILL(SEARCH('{AWS/ElastiCache,CacheClusterId} MetricName="DatabaseMemoryUsagePercentage" CacheClusterId=prod', 'Average', 3600), REPEAT)`
- Value: `$mean + (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * (($points - 1) / 2 + $repeated - $points + 72 * ((6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) > 0)) + abs($square - $mean * $mean - (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * (6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1)) * ($points * $points - 1) / 12) ** 0.5`; no data keeps the last state, and a missing series keeps its state for a day; while `$points >= 2` is false the rule keeps its state.
- Translation: Datadog's linear forecast of each node's hourly mean (its `max:` is across a node's series, of which there is one, and its forecast rolls each hour up by the mean), a line fitted to the last week, at its highest in the next three days plus one deviation, the top of Datadog's band. The band is one standard deviation of the week's points around the line; Datadog doesn't document how it sizes its band, and its `model='default'` may also refit after a level shift, where this is a plain least-squares fit.

### `redis-memory`

[PROD] Redis memory high · Datadog [23404601](https://us5.datadoghq.com/monitors/23404601) · notifies in Datadog

Already a Grafana rule: `redis-memory-crit`, `redis-memory-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), on the five prod nodes listed there; Datadog's `cacheclusterid:*prod*` would also take a prod node added later. The same query: each node's `DatabaseMemoryUsagePercentage` Maximum, averaged over 10 minutes, warning above 75 and critical above 90. Grafana pages on critical; Datadog's copy only notifies.

### `redis-evictions`

[PROD] Redis evicting keys · Datadog [23404599](https://us5.datadoghq.com/monitors/23404599) · notifies in Datadog

Already a Grafana rule: `redis-evictions-crit`, `redis-evictions-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), on the five prod nodes listed there; Datadog's `cacheclusterid:*prod*` would also take a prod node added later. The same query: each node's `Evictions` summed over 10 minutes, warning above 0 and critical above 1000. It notifies, as Datadog's does.

## `monitors/queues.ts`

Rule group `Datadog queues` (every 5m).

### `kafka-consumer-not-caught-up`

[PROD] Kafka consumer has not caught up in a day · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-52f5e5d19570-crit` (critical, > 100)
- `lag`: min over 24h. CloudWatch us-east-1: `SEARCH('{AWS/Kafka,"Cluster Name","Consumer Group",Topic} MetricName="SumOffsetLag" "Cluster Name"="prod-macro-event-kafka-cluster" NOT Topic="__amazon_msk_canary"', 'Minimum', 300)`
- `first`: min over 1h, ending 23h earlier. CloudWatch us-east-1: `SEARCH('{AWS/Kafka,"Cluster Name","Consumer Group",Topic} MetricName="SumOffsetLag" "Cluster Name"="prod-macro-event-kafka-cluster" NOT Topic="__amazon_msk_canary"', 'Minimum', 300)`
- `hours`: count over 24h. CloudWatch us-east-1: `SEARCH('{AWS/Kafka,"Cluster Name","Consumer Group",Topic} MetricName="SumOffsetLag" "Cluster Name"="prod-macro-event-kafka-cluster" NOT Topic="__amazon_msk_canary"', 'Minimum', 3600)`
- Value: `$lag + 0 * $first`; no data keeps the last state, and a missing series keeps its state for a day; while `$hours >= 21` is false the rule keeps its state.
- Translation: The smallest five-minute minimum of each group and topic's offset lag over the day: above 100 means it never got within 100 messages of the head all day. As Datadog's `requireFullWindow: true`, a group and topic is judged only on a full day: with a point in its first hour (so a new group can't fire before it has been behind for a day) and at most 3 hours without one. On a day that isn't full the rule keeps its state, as Datadog does.

### `kafka-consumer-lag-high`

[PROD] Kafka consumer far behind · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-e5784157b869-crit` (critical, > 5000000), `dd-e5784157b869-warn` (warning, > 2000000)
- `lag`: mean over 15m. CloudWatch us-east-1: `SEARCH('{AWS/Kafka,"Cluster Name","Consumer Group",Topic} MetricName="SumOffsetLag" "Cluster Name"="prod-macro-event-kafka-cluster" NOT Topic="__amazon_msk_canary"', 'Maximum', 60)`
- Value: `$lag`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: Each group and topic's offset lag, its per-minute maximum averaged over 15 minutes.

### `sqs-dlq-inflow`

[PROD] Messages landing in a prod dead-letter queue · Datadog [23404603](https://us5.datadoghq.com/monitors/23404603) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-6eb9d23d86eb-crit` (critical, > 50), `dd-6eb9d23d86eb-warn` (warning, > 0)
- `sent`: sum over 30m. CloudWatch us-east-1: `SEARCH('{AWS/SQS,QueueName} MetricName="NumberOfMessagesSent" QueueName=dlq QueueName=prod', 'Sum', 60)`
- Value: `$sent`.
- Translation: Messages sent to each prod dead-letter queue in 30 minutes: the 31 named `*-dlq-prod`, as Datadog's `queuename:*-dlq-prod`, and also the four FIFO ones (`*-dlq-prod.fifo`), which Datadog's pattern misses.

### `sqs-email-backfill-age`

[PROD] Email backfill queue falling behind · Datadog [23404611](https://us5.datadoghq.com/monitors/23404611) · notifies in Datadog

Already a Grafana rule: `sqs-email-backfill-age-crit`, `sqs-email-backfill-age-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: `ApproximateAgeOfOldestMessage` Maximum of email-service-backfill-queue-prod, averaged over 15 minutes, warning above 3600 and critical above 10800 seconds. It notifies, as Datadog's does.

### `sqs-work-queue-age`

[PROD] Prod work queue falling behind · Datadog [23404605](https://us5.datadoghq.com/monitors/23404605) · notifies in Datadog

Already a Grafana rule: `sqs-work-queue-age-crit`, `sqs-work-queue-age-warn`. The rule is in `prod-alerts.nix` (with its panel on the Prod alerts dashboard), with the same query: `ApproximateAgeOfOldestMessage` Maximum of the same five queues, averaged over 15 minutes, warning above 1800 and critical above 7200 seconds. Grafana pages on critical; Datadog's copy only notifies.

### `sqs-link-maintenance-age`

[PROD] Link maintenance queue falling behind · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-966546e0837b-crit` (critical, > 21600), `dd-966546e0837b-warn` (warning, > 10800)
- `age`: mean over 15m. CloudWatch us-east-1: `AWS/SQS ApproximateAgeOfOldestMessage {QueueName=email-service-link-maintenance-queue-prod} Maximum` per minute
- Value: `$age`; no data keeps the last state, and a missing series keeps its state for a day.
- Translation: The same CloudWatch metric, averaged over 15 minutes.

### `sqs-email-backfill-backlog-anomaly`

[PROD] Email backfill backlog growing abnormally · Datadog [23404602](https://us5.datadoghq.com/monitors/23404602) · notifies in Datadog

Comparison: Not compared yet.

- Rules: `dd-72a2745db8c3-crit` (critical, >= 3)
- `recent`: min over 30m. CloudWatch us-east-1: `SEARCH('{AWS/SQS,QueueName} MetricName="ApproximateNumberOfMessagesVisible" QueueName="email-service-backfill-queue-prod"', 'Average', 300)`
- `mean`: mean over 24h, ending 30m earlier. CloudWatch us-east-1: `SEARCH('{AWS/SQS,QueueName} MetricName="ApproximateNumberOfMessagesVisible" QueueName="email-service-backfill-queue-prod"', 'Average', 300)`
- `square`: mean over 24h, ending 30m earlier. CloudWatch us-east-1: `SEARCH('{AWS/SQS,QueueName} MetricName="ApproximateNumberOfMessagesVisible" QueueName="email-service-backfill-queue-prod"', 'Average', 300)^2`
- `peak`: max over 15m. CloudWatch us-east-1: `SEARCH('{AWS/SQS,QueueName} MetricName="ApproximateNumberOfMessagesVisible" QueueName="email-service-backfill-queue-prod"', 'Average', 300)`
- Value: `($recent - $mean) / (($square - $mean * $mean + 1) ** 0.5)`; no data keeps the last state, and a missing series keeps its state for a day; it fires only while `($peak - $mean) / (($square - $mean * $mean + 1) ** 0.5)` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back.
- Translation: Datadog's `anomalies(…, 'agile', 3)` with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the mean of the day before the window, which every five-minute point of the last 30 minutes that has data must clear (Datadog's `requireFullWindow` is off too). Once firing, it resolves when no point of the last 15 minutes is outside the band, Datadog's 15-minute recovery window. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise.

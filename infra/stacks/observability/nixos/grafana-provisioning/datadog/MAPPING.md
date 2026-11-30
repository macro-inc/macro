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
the threshold. Warning and critical are exclusive bands. No datapoints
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

Of 111 monitors, 82 are ported, 15 were Grafana rules already and 14 are not ported.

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
| `alb-low-healthy-hosts` | [16891631](https://us5.datadoghq.com/monitors/16891631) | page | ported, 2 rules |
| `alb-non-200-responses` | [1062605](https://us5.datadoghq.com/monitors/1062605) | page | ported, 4 rules |
| `alb-high-response-time` | [16891718](https://us5.datadoghq.com/monitors/16891718) | notify | ported, 2 rules |
| `lambda-error-count` | [1065393](https://us5.datadoghq.com/monitors/1065393) | page | ported, 2 rules |
| `document-text-extractor-prod` | [1291765](https://us5.datadoghq.com/monitors/1291765) | notify | ported, 2 rules |
| `document-text-extractor-dev` | [1291772](https://us5.datadoghq.com/monitors/1291772) | silent | ported, 2 rules |
| `web-app-source-errors-prod` | [1189349](https://us5.datadoghq.com/monitors/1189349) | page | not ported |
| `ai-provider-account-unavailable` | not deployed | page | ported, 1 rule |
| `firecracker-golden-secret-refused` | not deployed | page | not ported |
| `firecracker-host-memory` | not deployed | page | ported, 1 rule |
| `firecracker-host-unhealthy` | not deployed | page | not ported |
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
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})billing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})item(?:[^a-z0-9_.]|[^a-z0-9_]{2,})removal(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-purchase-refund-abandoned-prod`

[PROD] Computers: purchase refund abandoned for {{computer_id.name}} · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-e3b51c4b8009-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-purchase-refund-unmatched-prod`

[PROD] Computers: no purchase found to refund for {{computer_id.name}} · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-97f742477089-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})found(?:[^a-z0-9_.]|[^a-z0-9_]{2,})no(?:[^a-z0-9_.]|[^a-z0-9_]{2,})paid(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-needs-operator-prod`

[PROD] Computers: {{computer_id.name}} needs an operator · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-50b200295225-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})needs(?:[^a-z0-9_.]|[^a-z0-9_]{2,})an(?:[^a-z0-9_.]|[^a-z0-9_]{2,})operator)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-agent-invite-undo-abandoned-prod`

[PROD] Computers: agent not taken back for {{computer_id.name}} · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-85f096e8d2b4-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:agent(?:[^a-z0-9_.]|[^a-z0-9_]{2,})invite(?:[^a-z0-9_.]|[^a-z0-9_]{2,})undo(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.

### `computer-billing-removal-abandoned-dev`

[DEV] Computers: billing item removal abandoned for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8c6a191970d6-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})billing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})item(?:[^a-z0-9_.]|[^a-z0-9_]{2,})removal(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-purchase-refund-abandoned-dev`

[DEV] Computers: purchase refund abandoned for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-d03642d943ce-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-purchase-refund-unmatched-dev`

[DEV] Computers: no purchase found to refund for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-7c08a86d3892-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase(?:[^a-z0-9_.]|[^a-z0-9_]{2,})refund(?:[^a-z0-9_.]|[^a-z0-9_]{2,})found(?:[^a-z0-9_.]|[^a-z0-9_]{2,})no(?:[^a-z0-9_.]|[^a-z0-9_]{2,})paid(?:[^a-z0-9_.]|[^a-z0-9_]{2,})purchase)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-agent-invite-undo-abandoned-dev`

[DEV] Computers: agent not taken back for {{computer_id.name}} · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5c3822f8b830-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:agent(?:[^a-z0-9_.]|[^a-z0-9_]{2,})invite(?:[^a-z0-9_.]|[^a-z0-9_]{2,})undo(?:[^a-z0-9_.]|[^a-z0-9_]{2,})abandoned)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [1h]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

### `computer-needs-operator-dev`

[DEV] Computers: {{computer_id.name}} needs an operator · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-8cfebb0bf580-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (computer_id) (count_over_time({service_name="agent-harness-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:computer(?:[^a-z0-9_.]|[^a-z0-9_]{2,})needs(?:[^a-z0-9_.]|[^a-z0-9_]{2,})an(?:[^a-z0-9_.]|[^a-z0-9_]{2,})operator)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, on dev's logs.

## `monitors/stripe-inbox.ts`

Rule groups `Datadog stripe-inbox` (every 1m), `Datadog stripe-inbox every 15m` (every 15m).

### `stripe-inbox-dead-letter-prod`

[PROD] Stripe inbox: {{consumer.name}} dead-lettered an event · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-614dae04bc76-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursor(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})lettered|stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursors)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))"| detected_level="error" [30m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`. Validated on dev's logs, where the same query finds `personal_plan` dead cursors and `computers` backlog lines. Prod logs reach Loki when authentication-service's prod sending is turned on; until then this rule has no data.

### `stripe-inbox-backlog-prod`

[PROD] Stripe inbox: {{consumer.name}} is applying events late · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-65ae2dd3f88e-crit` (critical, > 5)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})backlog)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`. Validated on dev's logs, where the same query finds `personal_plan` dead cursors and `computers` backlog lines. Prod logs reach Loki when authentication-service's prod sending is turned on; until then this rule has no data.

### `stripe-inbox-dead-letter-dev`

[DEV] Stripe inbox: {{consumer.name}} dead-lettered an event · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-e2707c286ca3-crit` (critical, > 0)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursor(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})lettered|stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})dead(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cursors)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))"| detected_level="error" [30m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`, on dev's logs.

### `stripe-inbox-backlog-dev`

[DEV] Stripe inbox: {{consumer.name}} is applying events late · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-117feab292ec-crit` (critical, > 5)
- `lines`: instant query. Loki: `sum by (consumer) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})inbox(?:[^a-z0-9_.]|[^a-z0-9_]{2,})backlog)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [15m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `consumer`, on dev's logs.

### `stripe-audit-mismatch-prod`

[PROD] Stripe audit: {{kind.name}} mismatch · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-5b923d77b029-crit` (critical, > 0), in `Datadog stripe-inbox every 15m`
- `lines`: instant query. Loki: `sum by (kind) (count_over_time({service_name="authentication-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})audit(?:[^a-z0-9_.]|[^a-z0-9_]{2,})mismatch)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [1d]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki, per `kind`, once authentication-service's prod logs reach Loki. It evaluates every 15 minutes, not every minute, because each evaluation reads a day of the service's logs.

### `stripe-audit-mismatch-dev`

[DEV] Stripe audit: {{kind.name}} mismatch · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-615c62189261-crit` (critical, > 0), in `Datadog stripe-inbox every 15m`
- `lines`: instant query. Loki: `sum by (kind) (count_over_time({service_name="authentication-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:stripe(?:[^a-z0-9_.]|[^a-z0-9_]{2,})audit(?:[^a-z0-9_.]|[^a-z0-9_]{2,})mismatch)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [1d]))`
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
- Translation: Datadog's log query in Loki, per `harness`. Datadog searches every service; this reads cloud-storage-service, the only one that logs the event (crates/harnesses' router, and in Datadog's last week). Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `harness-presence-disagreement-dev`

[DEV] Harness presence: {{harness.name}} online but reported offline · Datadog not deployed · sends nothing in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-ef7f60973a36-crit` (critical, > 5)
- `events`: instant query. Loki: `sum by (harness) (count_over_time({service_name="cloud-storage-service", deployment_environment="dev"} | telemetry_event="harness_presence_disagreement" [15m]))`
- Value: `$events`.
- Translation: Datadog's log query in Loki, per `harness`. Datadog searches every service; this reads cloud-storage-service, the only one that logs the event (crates/harnesses' router, and in Datadog's last week).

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
- `lines`: instant query. Loki: `sum(count_over_time({service_name="notification-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})publish(?:[^a-z0-9_.]|[^a-z0-9_]{2,})notification(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delete(?:[^a-z0-9_.]|[^a-z0-9_]{2,})realtime(?:[^a-z0-9_.]|[^a-z0-9_]{2,})update)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [5m]))`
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
- `lines`: instant query. Loki: `sum(count_over_time({service_name="notification-service", deployment_environment="dev"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})publish(?:[^a-z0-9_.]|[^a-z0-9_]{2,})notification(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delete(?:[^a-z0-9_.]|[^a-z0-9_]{2,})realtime(?:[^a-z0-9_.]|[^a-z0-9_]{2,})update)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [5m]))`
- Value: `$lines`.
- Translation: Datadog's log query in Loki. Datadog searches every service; this reads notification-service, which runs the events listener that logs it (and the only one in Datadog's last week).

### `notification-retention-telemetry-export`

Notification retention: trace flush failed · Datadog [23404556](https://us5.datadoghq.com/monitors/23404556) · notifies in Datadog

Not ported. notification_retention_handler is a Lambda: its logs go to CloudWatch Logs (and from there to Datadog), not to Loki. Grafana's CloudWatch datasource could query them with Logs Insights, but the role it uses (`infra/k8s/observability/aws/modules/pod-identity.nix`) has no `logs:StartQuery`; adding it is a change to the cluster's AWS stack (OpenTofu), which needs an apply.

## `monitors/calls.ts`

Rule group `Datadog calls` (every 1m).

### `native-call-push-failing`

[PROD] Native call pushes failing · Datadog [23404575](https://us5.datadoghq.com/monitors/23404575) · notifies in Datadog

Comparison: None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-57f04b8c1095-crit` (critical, >= 1)
- `failures`: instant query. Loki: `sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:voip(?:[^a-z0-9_.]|[^a-z0-9_]{2,})push(?:[^a-z0-9_.]|[^a-z0-9_]{2,})SNS(?:[^a-z0-9_.]|[^a-z0-9_]{2,})delivery(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | error!~"(?s).*disabled.or.no.longer.exists.*" [1h]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.

## `monitors/oauth.ts`

Rule groups `Datadog oauth` (every 1m), `Datadog oauth every 5m` (every 5m).

### `oauth-linked-token-lookup-failing`

[PROD] OAuth linked-token lookup failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-a73e88e8dd02-crit` (critical, >= 3)
- `failures`: instant query. Loki: `sum(count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:failed(?:[^a-z0-9_.]|[^a-z0-9_]{2,})to(?:[^a-z0-9_.]|[^a-z0-9_]{2,})read(?:[^a-z0-9_.]|[^a-z0-9_]{2,})linked(?:[^a-z0-9_.]|[^a-z0-9_]{2,})GitHub(?:[^a-z0-9_.]|[^a-z0-9_]{2,})token)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | target=~"connectors.*" [15m]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki, on agent-harness-service, which runs the connectors crate. Prod logs reach Loki when agent-harness-service's prod sending is turned on; until then this rule has no data.

### `oauth-connection-flow-failing`

[PROD] OAuth connection flows failing · Datadog not deployed · notifies in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-b419c45db36a-crit` (critical, >= 3), in `Datadog oauth every 5m`
- `failures`: instant query. Loki: `sum(count_over_time({service_name="agent-harness-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:exchange_code_for_token(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed|MCP(?:[^a-z0-9_.]|[^a-z0-9_]{2,})OAuth(?:[^a-z0-9_.]|[^a-z0-9_]{2,})provider(?:[^a-z0-9_.]|[^a-z0-9_]{2,})rejected(?:[^a-z0-9_.]|[^a-z0-9_]{2,})authorization|Pipedream(?:[^a-z0-9_.]|[^a-z0-9_]{2,})connect(?:[^a-z0-9_.]|[^a-z0-9_]{2,})flow(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | target=~"connectors.*" | error!~"(?s).*(access_denied|user_cancelled|user_canceled).*" | reason!~"(?s).*(access_denied|user_cancelled|user_canceled).*" [1h]))`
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
- `failures`: instant query. Loki: `sum(count_over_time({service_name=~"document-cognition-service|cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:editing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})worker(?:[^a-z0-9_.]|[^a-z0-9_]{2,})returned|editing(?:[^a-z0-9_.]|[^a-z0-9_]{2,})worker(?:[^a-z0-9_.]|[^a-z0-9_]{2,})request(?:[^a-z0-9_.]|[^a-z0-9_]{2,})failed)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" [1h]))`
- Value: `$failures`.
- Translation: Datadog's log query in Loki, over both callers' logs. Prod logs reach Loki as each caller's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.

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
- `errors`: instant query. Loki: `sum by (graphql_resource) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:graphql(?:[^a-z0-9_.]|[^a-z0-9_]{2,})resolver(?:[^a-z0-9_.]|[^a-z0-9_]{2,})error)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [15m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki, per `graphql_resource` (Datadog's `@graphql.resource`). Validated on dev's logs, where the same query finds resolver errors by operation. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.

### `graphql-soup-web-cache-logs`

[PROD] GraphQL soup: web-app graphql-cache error logs · Datadog [23404589](https://us5.datadoghq.com/monitors/23404589) · notifies in Datadog

Comparison: None yet: prod browsers' logs aren't in Loki. Datadog has no event for it in its last 15 days.

- Rules: `dd-2caa6f9b1f85-crit` (critical, > 150), `dd-2caa6f9b1f85-warn` (warning, > 75)
- `errors`: instant query. Loki: `sum(count_over_time({service_name="web-app"} |~ "(?i)(?:^|[^a-z0-9_.]|(?:^|[^a-z0-9_])\\.)(?:graphql(?:[^a-z0-9_.]|[^a-z0-9_]{2,})cache)(?:$|[^a-z0-9_.]|\\.(?:$|[^a-z0-9_]))" | detected_level="error" [15m]))`
- Value: `$errors`.
- Translation: Datadog's log query in Loki: the browser's logs in every environment, as Datadog's query has no `env`. Browsers send their logs to Loki only from development builds so far; prod browsers send to Datadog (330 matching lines in its last week). The rule reads `graphql-cache` as the two words in sequence with any separators between them but a lone dot (`graphql.cache` is one word to Datadog's tokenizer); whether Datadog also matches the words apart its last 15 days can't tell: no error line had them apart.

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

## `monitors/rum.ts`

No rule group: none of its monitors listed here is ported.

### `web-app-source-errors-prod`

[PROD] Web-App Source Error · Datadog [1189349](https://us5.datadoghq.com/monitors/1189349) · pages in Datadog

Not ported. It counts distinct RUM views with source errors against all views, and nothing in Grafana records browser views: the web app's telemetry has no RUM equivalent there. Datadog has no data for it either (the monitor shows No Data).

## `monitors/ai-providers.ts`

Rule group `Datadog ai-providers` (every 1m).

### `ai-provider-account-unavailable`

[PROD] AI provider account suspended or out of credit · Datadog not deployed · pages in Datadog

Comparison: Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog.

- Rules: `dd-78dcab57915d-crit` (critical, >= 1)
- `unavailable`: instant query. Mimir: `sum by (provider, reason) (sum_over_time(macro_ai_provider_account_unavailable{deployment_environment="prod"}[5m]))`
- Value: `$unavailable`.
- Translation: The derived metric `macro_ai_provider_account_unavailable`, computed from the same log lines. On dev's it finds fireworks `suspended` (29 in a five-minute window this week). Prod logs reach it when agent-harness-service's prod sending is turned on.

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
- Value: `$pressure`.
- Translation: Used over high-watermark memory per host, averaged over 5 minutes at one-minute steps, from the gauges agent-harness-service reports per host (`host` is the gauges' own attribute; in Mimir from local stacks). On ECS the telemetry sidecar sets `deployment.environment` on every datapoint (`infra/packages/resources/src/resources/ecs-telemetry.alloy`), so the series carry `deployment_environment` as dev's do today; the sidecar writes `dev` for now, and turning on prod sending sets it from the stack (https://github.com/macro-inc/macro/pull/12204). No data until agent-harness-service's prod sending is turned on.

### `firecracker-host-unhealthy`

[PROD] Firecracker host agent unhealthy · Datadog not deployed · pages in Datadog

Not ported. Reads the host agent's `firecracker_host.ready` gauge, which reaches only the host's Datadog agent; as for the golden secret refusals, port it once the host sends its metrics to the cluster with per-host labels. Datadog's query is the per-host minimum's maximum over 2 minutes, below 1, with a 5-minute no-data alert per host.

## `monitors/macrodb.ts`

Rule group `Datadog macrodb every 5m` (every 5m).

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

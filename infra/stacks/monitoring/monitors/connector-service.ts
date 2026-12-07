// The connector service (services/connector_service, crates/connector/**;
// stack infra/stacks/connector-service). Every monitor exists twice, the
// same query and thresholds over `env:dev` and `env:prod`: prod's notify
// GoAlert (some page), dev's (`[DEV]`) stay in Datadog and notify no one.
// The alerts themselves, the metrics they read and the dashboard are in
// dashboards/connector-service.ts.
//
// The contract with the service; renaming any of these silences a monitor:
//
// - APM (`macro_tower_layers` request spans, `trace.http.server.request`,
//   `service:connector-service`, `DD_ENV` = the stack): the private API is
//   every resource but the public pages' GET routes and `/health`.
// - Spans, read by span-based metrics (resource_name is the span name):
//   - `connector.call` (core/src/service/call.rs): `provider`, `outcome`
//     (`answered` or an error kind: `needs_reauth`, `rate_limited`,
//     `unavailable`, ...), `status` (the vendor's HTTP status).
//   - `connector.refresh` (core/src/service/refresh.rs): `provider`,
//     `outcome` (`refreshed`, `reused`, `revoked`, `deferred`, `failed`).
//   - `connector.refresh_due` (core/src/service/housekeeping.rs):
//     `backed_off`, the due tokens waiting out a failed refresh.
//   - `connector.events.deliver_due` (outbound/src/events/delivery.rs):
//     `failed`, `delivered`.
//   - `connector.begin`, `connector.hosted.page`, `connector.hosted.callback`,
//     `connector.confirm` (inbound/src/private.rs, hosted.rs):
//     `connector.outcome` (`ok` or an error kind), `connector.provider`.
// - Logs (FireLens to Datadog, `service:connector-service`, `env` from
//   `dd_tags`), read by log-based metrics:
//   - `sealing a credential failed` and `a sealed credential didn't open`
//     (outbound/src/vault.rs, field `retryable`): the vault's KMS failures.
//   - `scheduled round failed; retrying next round`
//     (services/connector_service/src/scheduler.rs, field `job`).
// - AWS integration metrics by the stack's fixed names: ALB
//   `connector-service-<env>-alb`, NLB `connector-service-<env>-nlb`, WAF
//   `connector-service-<env>-waf`, RDS `connector-<env>`, ECS service
//   `connector-service-<env>*` on `cloud-storage-cluster-<env>`, NAT gateways
//   by their `project`/`environment` tags.
//
// Not measured yet, because the service emits no metric for it: the age of
// the oldest due token. `connector-housekeeping-lag` approximates it with
// the backed-off count; a gauge `connector.housekeeping.oldest_due_age_seconds`
// from `refresh_due` would replace it. The key-policy and IAM-change alerts
// are CloudWatch alarms in the connector stack (`events.ts`), not here.
//
// Apply after the service runs in an environment: before that, every
// monitor reads no data and stays quiet.
import {
  connectorServiceDashboard,
  CONNECTOR_ALERTS,
  SERVICE,
} from '../dashboards/connector-service';
import { prodMonitor } from '../prod-monitor';

export const CONNECTOR_ENVIRONMENTS = ['dev', 'prod'] as const;

for (const environment of CONNECTOR_ENVIRONMENTS) {
  for (const alert of CONNECTOR_ALERTS) {
    prodMonitor(`${alert.key}-${environment}`, {
      environment,
      title: alert.title,
      service: SERVICE,
      query: `${alert.window}:${alert.series(environment)} ${alert.comparator} ${alert.critical}`,
      monitorThresholds: {
        critical: alert.critical,
        ...(alert.warning === undefined ? {} : { warning: alert.warning }),
      },
      pages: alert.pages,
      description: alert.description,
      dashboard: connectorServiceDashboard.url,
      runbook: alert.runbook,
    });
  }
}

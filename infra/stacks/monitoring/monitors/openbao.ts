// Hosted OpenBao (Passwords' vault): the account vault in infra/stacks/openbao,
// one per environment.
//
// New monitors, not adopted. What each one reads is its contract:
//
// - Logs. Each vault's log group `openbao-<env>` (server and audit logs, and
//   the snapshot job's lines) reaches Datadog through the shared Firehose as
//   `service:openbao-<env>`, with no `env` tag.
//   - `acquired lock, enabling active operation`: OpenBao's core logs it each
//     time a node becomes the active node.
//   - `openbao raft snapshot saved` (`SNAPSHOT_SAVED_MESSAGE` in
//     infra/stacks/openbao/node-bootstrap.ts): the active node uploaded its
//     hourly snapshot. Fields in the message: `key`, `bytes`.
// - `KMS refused to sign the OpenBao login JWT` (warn), which DSS
//   (`service:cloud-storage-service`) logs from crates/openbao_jwt_signer
//   when KMS refuses a `Sign` call, with the AWS error `code`.
// - OpenBao telemetry, under its own metric names (`vault.core.unsealed`,
//   `vault.autopilot.*`, `vault.raft.commitTime`, `vault.audit.*`), tagged
//   `service:openbao-<env>` and `host`. Nothing ships these yet: the nodes run
//   no Datadog agent and have no route to Datadog (infra/stacks/openbao
//   README, "Monitoring"). Until a metrics path exists these monitors show no
//   data, and Datadog notifies no one for it.
//
// Renaming a log line, the log group or a metric tag silences its monitor.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

type Environment = 'dev' | 'prod';

/**
 * Where the hourly snapshot job runs. Its monitor alerts on silence, so it is
 * declared only once that environment's vault is deployed and initialized
 * with the `raft-snapshot` cert role (infra/stacks/openbao README, "Raft
 * snapshots"); before that it would alert from the moment it is applied.
 */
const SNAPSHOTS_DEPLOYED: Record<Environment, boolean> = {
  dev: false,
  prod: false,
};

const RUNBOOK = 'See infra/stacks/openbao/README.md';

for (const environment of ['dev', 'prod'] as const) {
  const service = `service:openbao-${environment}`;
  const prefix = `[${environment.toUpperCase()}] OpenBao`;
  const pages = environment === 'prod';
  const common = {
    tags: [`env:${environment}`, `service:openbao-${environment}`],
    priority: pages ? '2' : '3',
    includeTags: true,
    requireFullWindow: false,
    renotifyInterval: RENOTIFY_MINUTES,
  };

  new datadog.Monitor(
    `openbao-sealed-${environment}`,
    {
      ...common,
      name: `${prefix}: node {{host.name}} is sealed`,
      type: 'query alert',
      query: `max(last_5m):min:vault.core.unsealed{${service}} by {host} < 1`,
      message: `A vault node reports itself sealed, so it serves nothing, and with a majority sealed Passwords stops. KMS auto-unseal failed: check the seal key (disabled, policy changed, scheduled for deletion) and the node's KMS endpoint. ${RUNBOOK}, "Reaching a node".

${notify({ pages, environment })}`,
      monitorThresholds: { critical: '1' },
      onMissingData: 'default',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `openbao-leader-churn-${environment}`,
    {
      ...common,
      name: `${prefix}: the active node changed more than twice in an hour`,
      type: 'log alert',
      query: `logs("${service} \\"acquired lock, enabling active operation\\"").index("*").rollup("count").last("1h") > 2`,
      message: `Leadership keeps moving between nodes; each move fails requests in flight. Look for a node losing its network, a slow volume, or rolling nodes too fast (${RUNBOOK}, "Rolling the nodes").

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '2' },
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `openbao-autopilot-unhealthy-${environment}`,
    {
      ...common,
      name: `${prefix}: Raft autopilot reports the cluster unhealthy`,
      type: 'query alert',
      query: `max(last_10m):min:vault.autopilot.healthy{${service}} < 1`,
      message: `A Raft peer is failing autopilot's health checks (behind on the log, or not answering). Run \`bao operator raft autopilot state\` on a node. ${RUNBOOK}, "Reaching a node".

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '1' },
      onMissingData: 'default',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `openbao-failure-tolerance-${environment}`,
    {
      ...common,
      name: `${prefix}: one more node lost would stop the vault`,
      type: 'query alert',
      query: `max(last_15m):min:vault.autopilot.failure_tolerance{${service}} < 1`,
      message: `Autopilot's failure tolerance is 0: the cluster has a bare majority, so losing one more node stops Passwords. Bring the missing node back (its Auto Scaling group replaces a failed instance) before rolling anything. ${RUNBOOK}, "Rolling the nodes".

${notify({ pages, environment })}`,
      monitorThresholds: { critical: '1' },
      onMissingData: 'default',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `openbao-raft-commit-latency-${environment}`,
    {
      ...common,
      name: `${prefix}: Raft commits are slow`,
      type: 'query alert',
      query: `avg(last_15m):max:vault.raft.commitTime.95percentile{${service}} > 100`,
      message: `The 95th percentile Raft commit time is {{value}} ms: every write (saves, TOTP enrollments, logins) waits on it. Look for a slow EBS volume or a peer far behind.

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '100', warning: '50' },
      onMissingData: 'default',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `openbao-audit-failure-${environment}`,
    {
      ...common,
      name: `${prefix}: the audit device failed to log`,
      type: 'query alert',
      query: `sum(last_5m):sum:vault.audit.log_request_failure{${service}}.as_count() + sum:vault.audit.log_response_failure{${service}}.as_count() > 0`,
      message: `OpenBao refuses a request it cannot audit, so a failing audit device fails Passwords requests. The device writes to stdout, which Docker's awslogs driver ships: check the node's Docker daemon and its CloudWatch Logs endpoint.

${notify({ pages, environment })}`,
      monitorThresholds: { critical: '0' },
      onMissingData: 'default',
    },
    { dependsOn: goalertWebhooks }
  );

  if (SNAPSHOTS_DEPLOYED[environment]) {
    new datadog.Monitor(
      `openbao-snapshot-missing-${environment}`,
      {
        ...common,
        name: `${prefix}: no Raft snapshot in two hours`,
        type: 'log alert',
        query: `logs("${service} \\"openbao raft snapshot saved\\"").index("*").rollup("count").last("2h") < 1`,
        message: `The active node saves a Raft snapshot to S3 every hour and none has arrived for two hours, so the newest backup is getting old. On the active node, \`systemctl status openbao-snapshot\` and \`journalctl -u openbao-snapshot\`; the usual causes are the \`raft-snapshot\` cert role missing or an S3 or KMS denial. ${RUNBOOK}, "Raft snapshots".

${notify({ pages: false, environment })}`,
        monitorThresholds: { critical: '1' },
        onMissingData: 'default',
      },
      { dependsOn: goalertWebhooks }
    );
  }

  new datadog.Monitor(
    `openbao-jwt-sign-errors-${environment}`,
    {
      ...common,
      name: `${prefix}: KMS refused to sign Passwords logins`,
      type: 'log alert',
      query: `logs("service:cloud-storage-service env:${environment} \\"KMS refused to sign the OpenBao login JWT\\"").index("*").rollup("count").by("@code").last("15m") > 0`,
      message: `DSS could not sign its vault login with the KMS key (error {{code.name}}), so those Passwords requests failed. ThrottlingException means the account's asymmetric Sign quota; AccessDeniedException means the key policy, the DSS role's \`openbao-passwords-jwt-sign\` policy or the key alias changed. ${RUNBOOK}, "JWT signing key".

${notify({ pages, environment })}`,
      monitorThresholds: { critical: '0' },
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );
}

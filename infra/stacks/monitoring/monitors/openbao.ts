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
//   - `failed to contact quorum of nodes, stepping down` /
//     `pre-vote campaign failed`: Raft logs these when the leader loses quorum
//     or a node cannot elect a leader.
//   - `openbao raft snapshot saved` (`SNAPSHOT_SAVED_MESSAGE` in
//     infra/stacks/openbao/node-bootstrap.ts): the active node uploaded its
//     hourly snapshot. Fields in the message: `key`, `bytes`.
// - `KMS refused to sign the OpenBao login JWT` (warn), which DSS
//   (`service:cloud-storage-service`) logs from crates/openbao_jwt_signer
//   when KMS refuses a `Sign` call, with the AWS error `code`.
//
// Seal state, autopilot health and failure tolerance, Raft commit latency and
// audit failures need OpenBao's telemetry, which nothing ships yet (the nodes
// have no route to Datadog; infra/stacks/openbao README, "Monitoring"). Their
// monitors come with that metrics path, not before it.
//
// The snapshot monitor alerts on silence, so apply this stack for an
// environment only once its first snapshot is in the bucket.
//
// Renaming a log line or the log group silences its monitor.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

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
    `openbao-quorum-lost-${environment}`,
    {
      ...common,
      name: `${prefix}: Raft quorum lost or election failing`,
      type: 'log alert',
      query: `logs("${service} (\\"failed to contact quorum of nodes, stepping down\\" OR \\"pre-vote campaign failed\\")").index("*").rollup("count").last("5m") > 0`,
      message: `An OpenBao node lost Raft quorum or failed a pre-vote election, so the cluster may have no active leader and write/login requests will fail. Check peer health and logs in Datadog (${service}) and roll any down node one at a time without wiping its EBS volume (${RUNBOOK}, "Rolling the nodes").

${notify({ pages, environment })}`,
      monitorThresholds: { critical: '0' },
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );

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

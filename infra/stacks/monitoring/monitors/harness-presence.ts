// Harness presence: whether the service's "connected" agrees with macrod.
//
// New monitor, not adopted. It reads a structured log event, keyed by
// `telemetry_event`, so the fields below are its contract:
//
// - `harness_presence_disagreement`, from cloud-storage-service, at most once
//   a minute per harness: macrod says it holds a runtime connection and the
//   service reads that harness as offline. Fields: `harness`.
//
// Ids are opaque harness uuids. Macrod sends the signal only once its connection
// has been up for a full minute, so a healthy reconnect never reaches it.
//
// Each harness is judged on its own (more than 5 in 15 minutes), but the
// monitor notifies once for all of them: the usual cause is shared, e.g.
// agent-harness-service's lease renewals timing out while the database is slow
// (2026-12-12, 87 harnesses at once), and one alert per harness buried it.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

for (const environment of ['dev', 'prod'] as const) {
  const env = `env:${environment}`;

  new datadog.Monitor(
    `harness-presence-disagreement-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Harness presence: machines online but reported offline`,
      type: 'log alert',
      query: `logs("@telemetry_event:harness_presence_disagreement ${env}").index("*").rollup("count").by("@harness").last("15m") > 5`,
      message: `At least one macrod has held a runtime connection for five minutes or more while the service reports its harness offline, so the app marks its agents unavailable. The monitor judges each harness alone and notifies once for all of them.

List the harnesses: @telemetry_event:harness_presence_disagreement, grouped by @harness. Many at once usually means leases stopped renewing: search service:agent-harness-service ("harness runtime lease renewal timed out" OR "failed to renew harness runtime leases") and check the database. One harness: search @harness:<id> @telemetry_event:(harness_runtime_connected OR harness_runtime_disconnected OR harness_runtime_lease_restored); a live connection with no row is on the replica named in those events. See crates/ai/sessions/agent_harness/AGENTS.md.

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '5' },
      tags: [env, 'service:agent-harness-service'],
      priority: environment === 'prod' ? '2' : '3',
      includeTags: true,
      requireFullWindow: false,
      renotifyInterval: RENOTIFY_MINUTES,
      // One notification for the monitor, not one per harness.
      notifyBies: ['*'],
      // Daemons older than this signal send nothing; that is not a disagreement.
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );
}

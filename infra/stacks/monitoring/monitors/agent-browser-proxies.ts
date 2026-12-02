// Agent browser residential proxies: the pool agent teammates' browsers
// egress through.
//
// New monitors, not adopted. Each reads a log event with a fixed message,
// written by crates/team_agents in authentication-service, so these strings
// are their contract (see crates/team_agents/AGENTS.md):
//
// - `agent browser proxy pool exhausted`, error level: a teammate's browser
//   asked for a proxy and none was free, so it stays down. Fields: `waiting`,
//   `free`, `bound`, `total`.
// - `agent browser proxy pool running low`, warn level: binding a proxy left
//   bound/total at or above 0.8. Fields: `waiting`, `free`, `bound`, `total`.
// - `agent browser proxy marked bad`, warn level: a proxy failed and was taken
//   out of the pool. Fields: `proxy_id`.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const RUNBOOK = `Import more proxies with the authentication service's \`agent_browser_proxies import\` CLI. See crates/team_agents/AGENTS.md.`;

for (const environment of ['dev', 'prod'] as const) {
  const env = `env:${environment}`;

  new datadog.Monitor(
    `agent-browser-proxy-pool-exhausted-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Agent browser proxies: pool exhausted`,
      type: 'log alert',
      query: `logs("service:authentication-service status:error \\"agent browser proxy pool exhausted\\" ${env}").index("*").rollup("count").last("15m") > 0`,
      message: `No residential proxy was free when an agent teammate's browser asked for one. Teammates with the residential browser network keep their browsers down, showing 'waiting for a residential IP', until a proxy is free.

The log's waiting, free, bound and total fields show how short the pool is. ${RUNBOOK}

${notify({ pages: environment === 'prod', environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:authentication-service'],
      priority: environment === 'prod' ? '2' : '3',
      includeTags: true,
      requireFullWindow: false,
      renotifyInterval: RENOTIFY_MINUTES,
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );

  // Datadog requires a critical threshold, so this one alerts at critical
  // without paging: notify routes it to the Notify channel, as a warning.
  new datadog.Monitor(
    `agent-browser-proxy-pool-low-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Agent browser proxies: pool running low`,
      type: 'log alert',
      query: `logs("service:authentication-service status:warn \\"agent browser proxy pool running low\\" ${env}").index("*").rollup("count").last("1h") > 0`,
      message: `At least 80% of the residential proxies are bound to agent teammates. When the rest are taken, further teammates' browsers stay down, showing 'waiting for a residential IP', until a proxy is free.

The log's waiting, free, bound and total fields show what is left. ${RUNBOOK}

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:authentication-service'],
      priority: '3',
      includeTags: true,
      requireFullWindow: false,
      renotifyInterval: RENOTIFY_MINUTES,
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );

  new datadog.Monitor(
    `agent-browser-proxy-marked-bad-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Agent browser proxies: {{proxy_id.name}} marked bad`,
      type: 'log alert',
      query: `logs("service:authentication-service status:warn \\"agent browser proxy marked bad\\" ${env}").index("*").rollup("count").by("@proxy_id").last("1h") > 0`,
      message: `Residential proxy {{proxy_id.name}} failed and was taken out of the pool, so the pool is one proxy smaller. If the pool runs out, agent teammates' browsers stay down, showing 'waiting for a residential IP', until a proxy is free.

Check the proxy with its provider; replace it if it stays bad. ${RUNBOOK}

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:authentication-service'],
      priority: '4',
      includeTags: true,
      requireFullWindow: false,
      renotifyInterval: RENOTIFY_MINUTES,
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );
}

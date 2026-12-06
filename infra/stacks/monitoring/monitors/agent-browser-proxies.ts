// Agent browser residential proxies: the pool agent teammates' browsers
// egress through.
//
// New monitors, not adopted. Each reads a log event with a fixed message,
// written by crates/ai/teammates/team_agents in agent-harness-service, so these strings
// are their contract (see crates/ai/teammates/team_agents/AGENTS.md):
//
// - `agent browser proxy pool exhausted`, warn level, once per replica when
//   the pool's round finds it newly so (not every round: an empty pool is
//   expected, its teammates browse directly): after serving the line,
//   teammates whose computers are asking still wait for a proxy, so their
//   browsers run directly from their computers until one frees up. A waiter
//   whose computer stopped asking isn't counted. Fields: `waiting`,
//   `waiting_asking`, `free`, `leased`, `usable`. The round span's
//   `pool_state` and the `agent_browser_proxy.*` gauges carry it every round.
// - `agent browser proxy pool running low`, warn level, once per change in
//   the same way: at least 80% of usable proxies are leased, or none is free
//   while nobody waits yet. Fields: `waiting`, `waiting_asking`, `free`,
//   `leased`, `usable`.
// - `agent browser proxy marked bad`, warn level: a proxy failed Macro's
//   checks and left the pool; its teammate moved to another proxy, or to
//   direct if none was free. Fields: `proxy_id`.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const RUNBOOK = `Import more proxies with \`teammates_admin proxies import\`. See tooling/teammates_admin/AGENTS.md.`;

for (const environment of ['dev', 'prod'] as const) {
  const env = `env:${environment}`;

  new datadog.Monitor(
    `agent-browser-proxy-pool-exhausted-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Agent browser proxies: pool exhausted`,
      type: 'log alert',
      query: `logs("service:agent-harness-service status:warn \\"agent browser proxy pool exhausted\\" ${env}").index("*").rollup("count").last("15m") > 0`,
      message: `The residential proxy pool has no proxy free for teammates whose computers are asking for one. Those teammates' browsers are not down: they run directly from their computers' datacenter addresses (their teammate panel's Computer pane says Network: Direct, no residential IP free) until a proxy frees up or the pool is refilled; then they move to a residential IP at a quiet point.

The log's waiting_asking, free, leased and usable fields show how short the pool is. ${RUNBOOK}

${notify({ pages: environment === 'prod', environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:agent-harness-service'],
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
      query: `logs("service:agent-harness-service status:warn \\"agent browser proxy pool running low\\" ${env}").index("*").rollup("count").last("1h") > 0`,
      message: `At least 80% of the residential proxies are leased to agent teammates, or none is free though no teammate waits yet. When the rest are taken, further teammates' browsers run directly from their computers (not down) until a proxy frees up.

The log's free, leased and usable fields show what is left. ${RUNBOOK}

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:agent-harness-service'],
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
      query: `logs("service:agent-harness-service status:warn \\"agent browser proxy marked bad\\" ${env}").index("*").rollup("count").by("@proxy_id").last("1h") > 0`,
      message: `Residential proxy {{proxy_id.name}} failed Macro's checks and was taken out of the pool, so the pool is one proxy smaller. Its teammate moved to another proxy, or runs directly if none was free. A provider that rotated its password, or fixed the proxy: import the list again to revive it.

Check the proxy with its provider; replace it if it stays bad. ${RUNBOOK}

${notify({ pages: false, environment })}`,
      monitorThresholds: { critical: '0' },
      tags: [env, 'service:agent-harness-service'],
      priority: '4',
      includeTags: true,
      requireFullWindow: false,
      renotifyInterval: RENOTIFY_MINUTES,
      onMissingData: 'resolve',
    },
    { dependsOn: goalertWebhooks }
  );
}

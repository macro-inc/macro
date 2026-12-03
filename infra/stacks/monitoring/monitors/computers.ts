// Macro computers: fleet and agent take-back failures that need a person.
//
// New monitors, not adopted. Each reads an error-level log event with a fixed
// message, written by crates/agents/hosted_runtimes, so these strings are their
// contract (see crates/agents/hosted_runtimes/AGENTS.md):
//
// - `agent invite undo abandoned`, from authentication-service: a computer
//   bought for an agent teammate was released after failing its first start,
//   and taking the agent back failed for its whole attempt cap. Fields:
//   `computer_id`, `effect_id`, `attempts`.
// - `computer needs an operator`, from agent-harness-service: a computer gave
//   up restarting, a fleet effect failed for good, or its resources drifted.
//   Fields: `computer_id`, `reason`.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

for (const environment of ['dev', 'prod'] as const) {
  const env = `env:${environment}`;

  new datadog.Monitor(
    `computer-agent-invite-undo-abandoned-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Computers: agent not taken back for {{computer_id.name}}`,
      type: 'log alert',
      query: `logs("service:authentication-service status:error \\"agent invite undo abandoned\\" ${env}").index("*").rollup("count").by("@computer_id").last("1h") > 0`,
      message: `Computer {{computer_id.name}} was released after failing its first start, and taking back the agent teammate it was bought for failed for its whole retry budget. The agent may still hold its seat, membership, keys and repository with no computer.

Remove the agent from the team's Members settings, or find it by hosted_runtime.agent_user_id for this computer. Search @computer_id:{{computer_id.name}} "agent effect failed" for the errors. See crates/agents/hosted_runtimes/AGENTS.md.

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
    `computer-needs-operator-${environment}`,
    {
      name: `[${environment.toUpperCase()}] Computers: {{computer_id.name}} needs an operator`,
      type: 'log alert',
      query: `logs("service:agent-harness-service status:error \\"computer needs an operator\\" ${env}").index("*").rollup("count").by("@computer_id").last("15m") > 0`,
      message: `Computer {{computer_id.name}} paged: it gave up restarting, a fleet effect failed for good, or its resource limits drifted. The log's reason says which.

Retry it from Settings or POST /team/computers/{id}/retry once the cause is fixed. See crates/agents/hosted_runtimes/AGENTS.md.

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
}

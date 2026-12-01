/**
 * The mcp area's context: the harness client, the call ledger and the
 * guards, built once. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { guards } from '../../agent/guards/index.ts';
import type { Base } from '../../context/index.ts';
import { ledgerDirectory, limits, owner, wakeVariable } from './config.ts';
import { harness } from './harness.ts';
import type { McpPorts } from './index.ts';
import { fileCallLedger } from './ledger.ts';

const harnessService = 'agent-harness';

export const mcpContext = ({
  macro,
  relay,
  clock,
  disk,
  join,
  state,
  config,
  trace,
}: Pick<
  Base,
  'macro' | 'relay' | 'clock' | 'disk' | 'join' | 'state' | 'config' | 'trace'
>) => {
  // A script's process is given the wake it runs in by the running agent;
  // anything else (`bin/agent` from a shell) runs outside one.
  const given = process.env[wakeVariable];
  const mcp: McpPorts = {
    harness: harness({
      fetch: (request) => fetch(request),
      // In a script's process this is the relay, which swaps its capability for the agent's key.
      endpoint: async (target) => {
        // The stdio servers are the relay's own: the agent's process hosts them.
        if (target === 'relay') {
          const { url, token } = await relay();
          return { origin: url, key: token };
        }
        const client = (await macro())._client;
        const auth = client.authConfig;
        const origin = client.hosts[harnessService];
        if (auth.type !== 'user' || typeof auth.apiKey !== 'string')
          throw new Error("connected apps take the agent's user API key");
        return { origin, key: auth.apiKey };
      },
      deadline: (ms) => AbortSignal.timeout(ms),
      answerBytes: limits.answerBytes,
    }),
    ledger: fileCallLedger({
      disk,
      join,
      directory: join(state.run(owner), ledgerDirectory),
    }),
    guards,
    wake: given === undefined || given === '' ? undefined : given,
    clock,
    timeZone: config.timeZone,
    caps: config.mcpCalls,
    limits,
    trace,
    cwd: config.root,
  };
  return behavior<Base>().decorate({ mcp });
};

export type McpArea = ContextOf<ReturnType<typeof mcpContext>>;

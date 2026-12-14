/**
 * The mcp area's context: the harness client, the call ledger and the
 * guards, built once. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { guards } from '../../agent/guards/index.ts';
import type { Base } from '../../context/index.ts';
import {
  ledgerDirectory,
  limits,
  ownConfigDirectory,
  ownConfigFile,
  owner,
  wakeVariable,
} from './config.ts';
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
  // anything else (`bin/agent` from a shell) runs outside one. Read dynamically
  // so a warm script worker carries each script's own wake id.
  const mcp: McpPorts = {
    harness: harness({
      fetch: (request) => fetch(request),
      // In a script's process this is the relay, which swaps its capability for the agent's key.
      endpoint: async () => {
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
    // The agent's own servers are its relay's: its process hosts them.
    local: harness({
      fetch: (request) => fetch(request),
      endpoint: async () => {
        const { url, token } = await relay();
        return { origin: url, key: token };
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
    get wake() {
      const given = process.env[wakeVariable];
      return given === undefined || given === '' ? undefined : given;
    },
    clock,
    timeZone: config.timeZone,
    caps: config.mcpCalls,
    limits,
    trace,
    cwd: config.root,
    ownFile: {
      path: join(config.root, ownConfigDirectory, ownConfigFile),
      read: () =>
        disk.read(join(config.root, ownConfigDirectory, ownConfigFile)),
      write: (text) =>
        disk.write(join(config.root, ownConfigDirectory, ownConfigFile), text),
    },
  };
  return behavior<Base>().decorate({ mcp });
};

export type McpArea = ContextOf<ReturnType<typeof mcpContext>>;

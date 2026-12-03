/**
 * One wake on Pi's fake provider from a cold process, for `offline.test.ts`
 * to run under strace: `bun cold-wake.ts <root>`. It prints the reply.
 */
import 'temporal-polyfill/global';
import { join } from 'node:path';
import {
  fauxAssistantMessage,
  fauxProvider,
} from '@earendil-works/pi-ai/providers/faux';
import { emptyRuntime, piSessions } from '../../../context/pi.ts';
import { sessionFiles } from '../../../context/sessions.ts';
import { startToolHost } from '../../../context/tool-host/index.ts';
import { agentPi } from '../index.ts';

const [root] = process.argv.slice(2);
if (root === undefined) throw new Error('usage: cold-wake.ts <root>');

const runtime = await emptyRuntime();
const faux = fauxProvider({
  provider: 'anthropic',
  models: [{ id: 'claude-test' }],
});
runtime.registerNativeProvider(faux.provider);
faux.setResponses([fauxAssistantMessage('cold hello')]);

const agent = agentPi({
  roles: {
    brain: {
      model: { provider: 'anthropic', id: 'claude-test' },
      thinking: 'low',
    },
    deep: {
      model: { provider: 'anthropic', id: 'claude-test' },
      thinking: 'high',
    },
  },
  screenDriver: async () => 'agent',
  // One wake and no job: nothing to steer.
  notes: async () => undefined,
  running: { started: async () => {}, ended: async () => {} },
  openSession: piSessions({
    runtime: async () => runtime,
    agentDirectory: join(root, 'pi'),
    skills: [],
    time: {
      now: () => Temporal.Instant.from('2026-12-03T17:04:00Z'),
      ownerZone: async () => undefined,
      askOwner: true,
    },
  }),
  sessions: sessionFiles({
    directory: join(root, 'sessions'),
    cwd: root,
    join,
    now: () => Temporal.Now.instant().toString(),
  }),
  toolHost: (environment) => startToolHost({ sandbox: [], environment }),
  profile: () => ({
    budgetUsd: 1,
    timeoutMs: 60_000,
    cwd: root,
    directories: [],
  }),
  environment: async () => ({ PATH: process.env.PATH }),
  after: () => () => undefined,
  clock: { now: () => Temporal.Now.instant() },
  guards: [],
  record: async () => undefined,
  wakeId: () => '0190e3b0-0000-7000-8000-0000000000d1',
  status: {
    started: () => undefined,
    tool: () => undefined,
    ended: () => undefined,
  },
  billing: { finish: async () => undefined },
});

const woke = await agent.wake({
  request: 'say hello',
  systemPrompt: 'You are a teammate.',
  event: { name: 'conversations', payload: {} },
  state: {
    code: {
      catalog: '',
      script: { file: join(root, 'script.ts'), name: 'Script' },
      describe: async () => '',
      execute: async () => ({ kind: 'succeeded', output: 1, logs: '' }),
    },
  },
});
console.log(JSON.stringify(woke));

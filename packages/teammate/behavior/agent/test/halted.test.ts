import { expect, test } from 'bun:test';
import type { Agent, WakeContext, Woke } from '@macro-inc/muppet/core/agent';
import { stopRefused } from '../../capabilities/broadcast/stop.ts';
import { wakeOutcome } from '../../events/handlers/outcome.ts';
import { halted, haltedError } from '../halted.ts';

const wake: WakeContext = {
  request: 'hi',
  systemPrompt: '',
  event: { name: 'conversations', payload: {} },
  state: {
    code: {
      catalog: '',
      script: { file: '', name: '' },
      execute: async () => ({ kind: 'failed', error: 'no', logs: '' }),
      describe: async () => '',
    },
  },
};

test('no wake starts while stopped, whatever its event; one does after the resume', async () => {
  let stopped = true;
  const woken: string[] = [];
  const inner: Agent = {
    wake: async ({ event }): Promise<Woke> => {
      woken.push(event.name);
      return { kind: 'done', reply: 'ok' };
    },
  };
  const agent = halted({ agent: inner, stopped: async () => stopped });
  for (const name of ['conversations', 'schedules', 'macro.broadcast'])
    expect(await agent.wake({ ...wake, event: { name, payload: {} } })).toEqual(
      { kind: 'failed', error: haltedError }
    );
  expect(woken).toEqual([]);
  expect(stopRefused(haltedError)).toBe(true);
  expect(wakeOutcome({ kind: 'failed', error: haltedError })).toEqual({
    outcome: 'failed',
    category: 'stopped',
  });
  stopped = false;
  expect(await agent.wake(wake)).toEqual({ kind: 'done', reply: 'ok' });
  expect(woken).toEqual(['conversations']);
});

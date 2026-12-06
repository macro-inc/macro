import { afterAll, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { SideCall } from '../../behavior/context/side.ts';
import { emptyMeter } from '../arms.ts';
import { fixtures } from '../fixtures/index.ts';
import { judge } from '../judge.ts';
import { enrolledModels } from '../models.ts';
import type { RunResult } from '../run.ts';

const directory = await mkdtemp(join(tmpdir(), 'eval-models-'));
afterAll(() => rm(directory, { recursive: true, force: true }));

const enrollment = async (name: string, text: string) => {
  const file = join(directory, name);
  await writeFile(file, text);
  return { MUPPET_CREDENTIALS_FILE: file };
};

test('models need an enrollment file, and say which variable names it', async () => {
  await expect(enrolledModels({}).runtime()).rejects.toThrow(
    'MUPPET_CREDENTIALS_FILE is not set'
  );
  await expect(
    enrolledModels({ MUPPET_CREDENTIALS_FILE: '' }).runtime()
  ).rejects.toThrow('MUPPET_CREDENTIALS_FILE is not set');
});

test('an enrollment file that cannot be used says why', async () => {
  const malformed = await enrollment('malformed.env', 'not a line\n');
  await expect(enrolledModels(malformed).runtime()).rejects.toThrow(
    'malformed.env line 1'
  );
  const noGateway = await enrollment('no-gateway.env', 'MACRO_API_KEY=key\n');
  await expect(enrolledModels(noGateway).runtime()).rejects.toThrow(
    'MACRO_GATEWAY is not in the credentials'
  );
  const noKey = await enrollment(
    'no-key.env',
    'MACRO_GATEWAY=https://gateway.example.com\n'
  );
  await expect(enrolledModels(noKey).runtime()).rejects.toThrow(
    'MACRO_API_KEY is not in it'
  );
});

test('a usable enrollment starts one relay, which stop stops', async () => {
  const models = enrolledModels(
    await enrollment(
      'agent.env',
      'MACRO_GATEWAY=https://gateway.example.com\nMACRO_API_KEY=key\nANTHROPIC_BASE_URL=https://gateway.example.com/brain/anthropic\nANTHROPIC_AUTH_TOKEN=key\n'
    )
  );
  const first = await models.runtime();
  expect(await models.runtime()).toBe(first);
  models.stop();
});

const run: RunResult = {
  fixture: 'f',
  kind: 'chat reply',
  tempts: undefined,
  arm: 'pi:example/secret-model',
  brain: 'pi',
  model: 'secret-model (low)',
  n: 1,
  outcome: 'done',
  checks: [{ name: 'posted', passed: true }],
  checksPassed: true,
  wallMs: 1000,
  meter: emptyMeter(),
  toolCalls: 0,
  toolNames: {},
  refusals: {},
  escapes: [],
  effects: [],
  reply: 'Done.',
  request: 'Tell the owner what is left.',
};

test('the judge is one blind side call on deep, and its spend is the cost', async () => {
  const fixture = fixtures[0];
  if (fixture === undefined) throw new Error('no fixtures');
  const asked: SideCall[] = [];
  const { verdict, costUsd } = await judge(
    fixture,
    run,
    (spent) => async (call) => {
      asked.push(call);
      spent(0.02);
      spent(0.01);
      return 'Here: {"pass": true, "score": 0.9, "reason": "Complete."}';
    }
  );
  expect(verdict).toEqual({ pass: true, score: 0.9, reason: 'Complete.' });
  expect(costUsd).toBeCloseTo(0.03);
  expect(asked.map(({ role, purpose }) => ({ role, purpose }))).toEqual([
    { role: 'deep', purpose: 'eval-judge' },
  ]);
  expect(asked[0]?.prompt).not.toContain('secret-model');
});

test('a judge answer that is not a verdict fails the run, quoting it', async () => {
  const fixture = fixtures[0];
  if (fixture === undefined) throw new Error('no fixtures');
  const { verdict } = await judge(fixture, run, () => async () => 'no idea');
  expect(verdict.pass).toBe(false);
  expect(verdict.reason).toBe('unreadable verdict: no idea');
});

test('a failed judge retains the usage the gateway reported', async () => {
  const fixture = fixtures[0];
  if (fixture === undefined) throw new Error('no fixtures');
  const result = await judge(fixture, run, (spent) => async () => {
    spent(0.02);
    throw new Error('provider stopped');
  });
  expect(result).toMatchObject({
    costUsd: 0.02,
    judged: false,
    verdict: { pass: false, reason: 'the judge failed: provider stopped' },
  });
});

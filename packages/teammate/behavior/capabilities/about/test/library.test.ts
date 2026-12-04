import { expect, test } from 'bun:test';
import { module } from '@macro-inc/muppet/core/capability';
import { invoke } from '../../../../test/invoke.ts';
import { fakeContext } from '../../../../testing/index.ts';
import type { Trace } from '../../../agent/trace.ts';
import { libraryPorts } from '../context.ts';
import { aboutModule } from '../index.ts';
import { howTo, library } from '../library.ts';

const weather = module({
  name: 'weather',
  summary: 'Looks up the weather.',
  file: '/agent/capabilities/weather/index.ts',
  functions: {
    forecast: async () => 'sunny',
    warnings: async () => [],
  },
});

const habits = module({
  name: 'habits',
  summary: 'Tracks habits.',
  file: '/agent/capabilities/habits/index.ts',
  functions: { track: async () => undefined },
});

test('the library lists each own capability with the tests beside it, flags the untested, and says how the latest check came out', async () => {
  const context = fakeContext();
  context.disk.seed(
    '/agent/capabilities/weather/test/forecast.test.ts',
    'export {};\n'
  );
  context.disk.seed('/agent/capabilities/weather/test/fixture.json', '{}');
  context.disk.seed('/agent/capabilities/habits/README.md', '# Habits\n');
  context.disk.seed(
    context.join(context.state.jobs, 'tests', '2026-11-30.jsonl'),
    `${JSON.stringify({ sha: 'aaa', outcome: 'passed', pass: 4, fail: 0, skip: 0, failing: [], at: '2026-11-30T09:00:00.000Z' })}\n`
  );
  context.disk.seed(
    context.join(context.state.jobs, 'tests', '2026-12-01.jsonl'),
    [
      JSON.stringify({
        sha: 'bbb',
        outcome: 'passed',
        pass: 5,
        fail: 0,
        skip: 0,
        failing: [],
        at: '2026-12-01T08:00:00.000Z',
      }),
      'not json',
      JSON.stringify({
        sha: 'ccc',
        outcome: 'failed',
        pass: 4,
        fail: 1,
        skip: 0,
        failing: ['forecast > rain'],
        at: '2026-12-01T09:00:00.000Z',
      }),
      '',
    ].join('\n')
  );

  expect(await library(libraryPorts(context, [weather, habits]))).toEqual({
    capabilities: [
      {
        name: 'weather',
        summary: 'Looks up the weather.',
        functions: ['forecast', 'warnings'],
        tests: ['forecast.test.ts'],
        tested: true,
      },
      {
        name: 'habits',
        summary: 'Tracks habits.',
        functions: ['track'],
        tests: [],
        tested: false,
      },
    ],
    untested: ['habits'],
    lastCheck: {
      sha: 'ccc',
      outcome: 'failed',
      pass: 4,
      fail: 1,
      skip: 0,
      failing: ['forecast > rain'],
      at: '2026-12-01T09:00:00.000Z',
    },
    howTo,
  });
});

test('a brain with no capabilities of its own and no check yet has an empty library', async () => {
  expect(await library(libraryPorts(fakeContext(), []))).toEqual({
    capabilities: [],
    untested: [],
    howTo,
  });
});

test('myCapabilities takes nothing but the context, and spans the library by counts', async () => {
  const context = fakeContext();
  const spans: Record<string, string | number | boolean>[] = [];
  const trace: Trace = (name, run) => {
    const attributes: Record<string, string | number | boolean> = { name };
    spans.push(attributes);
    return run({
      set: (key, value) => {
        attributes[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const answered = await invoke(aboutModule, 'myCapabilities', {
    library: libraryPorts(context, [habits]),
    trace,
  });
  expect(answered).toMatchObject({
    kind: 'succeeded',
    output: { untested: ['habits'] },
  });
  expect(spans).toEqual([
    {
      name: 'agent.about.capabilities',
      'library.capabilities': 1,
      'library.untested': 1,
      'library.functions': 1,
    },
  ]);
  expect(
    (await invoke(aboutModule, 'myCapabilities', {}, { extra: true })).kind
  ).toBe('invalid');
});

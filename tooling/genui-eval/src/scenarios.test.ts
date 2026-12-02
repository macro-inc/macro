import { describe, expect, test } from 'bun:test';
import { scenarios } from '../scenarios';
import { metricsFor } from './run';
import { runProgram } from './sandbox';

describe('scenarios', () => {
  test('ids are unique and each case says what a good answer uses', () => {
    expect(new Set(scenarios.map((scenario) => scenario.id)).size).toBe(scenarios.length);
    for (const scenario of scenarios) {
      expect(scenario.expected.length).toBeGreaterThan(0);
      expect(scenario.facts.length).toBeGreaterThan(0);
    }
  });

  // The stubbed `macro` must answer every read the earlier program makes, or
  // the history the model reads would hold an error.
  for (const scenario of scenarios) {
    test(`${scenario.id}: the fetch program reads its data from the stub`, async () => {
      const source = `export async function main({ macro }: any) {\n${scenario.fetch}\n}\n`;
      const outcome = await runProgram(source, scenario.reads, '/nonexistent', 'exec-test');
      expect(outcome.error).toBeNull();
      expect(outcome.unmatched).toEqual([]);
      expect(outcome.activity.length).toBe(scenario.reads.length);
    });
  }
});

describe('metrics', () => {
  const base = {
    caseId: 'c',
    ask: '',
    model: 'm',
    modelId: 'm',
    surface: 'session' as const,
    round: '0',
    messages: [],
    programs: [],
    otherCalls: [],
    modelCalls: [],
    replyText: '',
    proseAfterView: 'Spend peaked in October.',
    error: null,
  };

  test('a view nested in a container counts its widgets and a retry is not a first-try success', () => {
    const metrics = metricsFor(
      {
        ...base,
        views: [
          { round: 0, raw: {}, decoded: null, error: 'view is missing "widgets"' },
          { round: 1, raw: {}, decoded: { widgets: [{ type: 'container', children: [{ type: 'chart' }] }] }, error: null },
        ],
      },
      ['chart'],
    );
    expect(metrics.validFirstTry).toBe(false);
    expect(metrics.validAfterRetries).toBe(true);
    expect(metrics.widgetTypes).toEqual(['container', 'chart']);
    expect(metrics.expectedHit).toBe(true);
    expect(metrics.proseWords).toBe(4);
  });

  test('no view hits only when none is expected', () => {
    expect(metricsFor({ ...base, views: [] }, ['none']).expectedHit).toBe(true);
    expect(metricsFor({ ...base, views: [] }, ['chart']).expectedHit).toBe(false);
  });
});

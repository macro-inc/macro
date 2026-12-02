import type {
  RoutineUsageSummary,
  RunUsagePart,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import { describe, expect, it } from 'vitest';
import type { HistoryRecord } from './history';
import type { StepDraft } from './routine-steps';
import {
  addTotals,
  allowancePercent,
  billedTotal,
  chartBars,
  chartDays,
  createdTotals,
  directTotals,
  formatPercent,
  formatTokens,
  heaviestRuns,
  modelRows,
  NO_USAGE,
  runBilledTotal,
  runStepRows,
  shareOf,
  stepRows,
  totalTokens,
  usageText,
  usageUnit,
  windowRuns,
  windowStart,
} from './usage';

const ROUTINE = 'routine-1';
const CHILD = 'routine-2';
const OTHER_CHILD = 'routine-3';

function totals(patch: Partial<UsageTotals>): UsageTotals {
  return { ...NO_USAGE, calls: 1, ...patch };
}

function part(patch: Partial<RunUsagePart>): RunUsagePart {
  return {
    ...totals({}),
    feature: 'routine',
    model: 'anthropic/claude-haiku-4-5',
    source: 'code',
    step: 0,
    ...patch,
  };
}

const STEPS: StepDraft[] = [
  {
    id: 'a',
    kind: 'code',
    title: ' Triage the thread ',
    summary: '',
    source: '',
    knobs: [],
  },
  {
    id: 'b',
    kind: 'agent',
    target: { kind: 'model', model: 'anthropic/claude-sonnet-5' },
    instructions: 'Reply or plan a follow-up\nThen tell me',
  },
];

function summary(patch: Partial<RoutineUsageSummary>): RoutineUsageSummary {
  return {
    from: new Date(2026, 10, 1).toISOString(),
    to: new Date(2026, 10, 4).toISOString(),
    total: NO_USAGE,
    routines: [],
    steps: [],
    models: [],
    days: [],
    runs: [],
    runsTruncated: false,
    shortened: false,
    partial: false,
    ...patch,
  };
}

function run(startedAt: Date, patch: Partial<HistoryRecord> = {}) {
  return {
    id: startedAt.toISOString(),
    startedAt: startedAt.toISOString(),
    success: true,
    ...patch,
  } satisfies HistoryRecord;
}

describe('usageUnit', () => {
  it('reads a share of the allowance when the plan has one', () => {
    expect(
      usageUnit({ unlimited: false, includedCents: 2000, periodStart: '' })
    ).toEqual({ kind: 'allowance', includedCents: 2000 });
  });

  it('reads tokens for unlimited plans and plans without an allowance', () => {
    expect(
      usageUnit({ unlimited: true, includedCents: 2000, periodStart: '' })
    ).toEqual({ kind: 'tokens' });
    expect(
      usageUnit({ unlimited: false, includedCents: 0, periodStart: '' })
    ).toEqual({ kind: 'tokens' });
  });
});

describe('allowancePercent', () => {
  it('matches Settings › Usage: used cents over included cents', () => {
    // $1.28 of a $20 allowance.
    expect(
      allowancePercent(1_280_000, { kind: 'allowance', includedCents: 2000 })
    ).toBeCloseTo(6.4);
  });
});

describe('formatPercent', () => {
  it('is as precise as the share needs', () => {
    expect(formatPercent(0)).toBe('0%');
    expect(formatPercent(0.004)).toBe('<0.01%');
    expect(formatPercent(0.281)).toBe('0.28%');
    expect(formatPercent(6.43)).toBe('6.4%');
    expect(formatPercent(72.4)).toBe('72%');
  });

  it('writes decimals for the locale', () => {
    expect(formatPercent(6.43, 'de-DE')).toBe('6,4%');
  });
});

describe('formatTokens', () => {
  it('fits a count in a few characters', () => {
    expect(formatTokens(940)).toBe('940');
    expect(formatTokens(2_940)).toBe('2.9k');
    expect(formatTokens(118_200)).toBe('118k');
    expect(formatTokens(1_420_000)).toBe('1.42M');
    expect(formatTokens(14_200_000)).toBe('14.2M');
  });
});

describe('usageText', () => {
  const spent = totals({
    countedCostMicros: 56_000,
    inputTokens: 30_000,
    cacheReadTokens: 11_200,
    outputTokens: 3_100,
  });

  it('reads the allowance share', () => {
    expect(usageText(spent, { kind: 'allowance', includedCents: 2000 })).toBe(
      '0.28%'
    );
  });

  it('reads tokens, cached ones included', () => {
    expect(usageText(spent, { kind: 'tokens' })).toBe('44.3k');
  });
});

describe('shareOf', () => {
  const allowance = { kind: 'allowance', includedCents: 2000 } as const;
  const tokensUnit = { kind: 'tokens' } as const;

  it('shares by counted cost on an allowance, else by tokens', () => {
    expect(
      shareOf(
        totals({ countedCostMicros: 1 }),
        totals({ countedCostMicros: 4 }),
        allowance
      )
    ).toBe(25);
    expect(
      shareOf(totals({ inputTokens: 1 }), totals({ inputTokens: 2 }), allowance)
    ).toBe(50);
    expect(shareOf(NO_USAGE, NO_USAGE, allowance)).toBe(0);
  });

  it('shares by tokens on a plan that reads tokens, whatever they cost', () => {
    // A cheap model's many tokens against a dear model's few.
    const cheap = totals({ countedCostMicros: 1, inputTokens: 900 });
    const dear = totals({ countedCostMicros: 9, inputTokens: 100 });
    expect(shareOf(cheap, addTotals(cheap, dear), tokensUnit)).toBe(90);
    expect(
      modelRows(
        [
          { ...dear, feature: 'routine', model: 'sonnet' },
          { ...cheap, feature: 'routine', model: 'haiku' },
        ],
        tokensUnit
      ).map((row) => row.model)
    ).toEqual(['haiku', 'sonnet']);
    expect(
      heaviestRuns(
        [
          { runId: 'dear', ...dear },
          { runId: 'cheap', ...cheap },
        ],
        tokensUnit
      ).map((run) => run.runId)
    ).toEqual(['cheap', 'dear']);
  });
});

describe('windowStart', () => {
  const now = new Date(2026, 10, 30, 15, 30);

  it('starts day windows at midnight so every day is whole', () => {
    expect(windowStart('7d', now, undefined)).toBe(
      new Date(2026, 10, 24).toISOString()
    );
    expect(windowStart('30d', now, undefined)).toBe(
      new Date(2026, 10, 1).toISOString()
    );
  });

  it('reads the cycle from the billing period and all from creation', () => {
    expect(windowStart('cycle', now, '2026-11-14T00:00:00Z')).toBe(
      '2026-11-14T00:00:00Z'
    );
    expect(windowStart('cycle', now, undefined)).toBeNull();
    expect(windowStart('all', now, undefined)).toBeUndefined();
  });
});

describe('billedTotal', () => {
  it('leaves out code rewrites, which are never billed', () => {
    const upgrade = {
      ...totals({ inputTokens: 500 }),
      routineId: ROUTINE,
      runs: 0,
      source: 'sdk_upgrade' as const,
    };
    const code = {
      ...totals({ inputTokens: 100, countedCostMicros: 10 }),
      routineId: ROUTINE,
      runs: 2,
      source: 'code' as const,
      step: 0,
    };
    expect(
      billedTotal(
        summary({ total: addTotals(upgrade, code), steps: [upgrade, code] })
      )
    ).toEqual(totals({ inputTokens: 100, countedCostMicros: 10 }));
  });
});

describe('rewrites for a new SDK', () => {
  const rewrite = (routineId: string, inputTokens: number) => ({
    ...totals({ inputTokens, costMicros: 40 }),
    routineId,
    runs: 1,
    source: 'sdk_upgrade' as const,
    step: 0,
  });
  const code = (routineId: string, countedCostMicros: number) => ({
    ...totals({ inputTokens: 100, countedCostMicros }),
    routineId,
    runs: 2,
    source: 'code' as const,
    step: 0,
  });
  const read = summary({
    total: [
      rewrite(ROUTINE, 500),
      code(ROUTINE, 10),
      rewrite(CHILD, 700),
      code(CHILD, 4),
    ].reduce<UsageTotals>(addTotals, NO_USAGE),
    routines: [
      {
        ...addTotals(rewrite(ROUTINE, 500), code(ROUTINE, 10)),
        routineId: ROUTINE,
      },
      { ...addTotals(rewrite(CHILD, 700), code(CHILD, 4)), routineId: CHILD },
    ],
    steps: [
      rewrite(ROUTINE, 500),
      code(ROUTINE, 10),
      rewrite(CHILD, 700),
      code(CHILD, 4),
    ],
    models: [
      { ...code(ROUTINE, 14), feature: 'routine', model: 'haiku' },
      {
        ...rewrite(ROUTINE, 1200),
        feature: 'routine_code_upgrade',
        model: 'sonnet',
      },
    ],
    days: [
      { ...rewrite(CHILD, 700), day: '2026-11-02', direct: false },
      { ...code(CHILD, 4), day: '2026-11-02', direct: false },
    ],
  });
  const tokensUnit = { kind: 'tokens' } as const;

  it('count in no total, a created routine’s included', () => {
    expect(totalTokens(directTotals(read, ROUTINE))).toBe(100);
    expect(
      createdTotals(read, ROUTINE, tokensUnit).map((row) => [
        row.routineId,
        totalTokens(row.totals),
      ])
    ).toEqual([[CHILD, 100]]);
    expect(modelRows(read.models, tokensUnit).map((row) => row.model)).toEqual([
      'haiku',
    ]);
    const [, day] = chartDays(read, []);
    expect(totalTokens(day?.usage.created ?? NO_USAGE)).toBe(100);
  });

  it('show apart in one row of their own, after what the routine created', () => {
    const rows = stepRows(read, ROUTINE, STEPS);
    expect(rows.map((row) => [row.key, totalTokens(row.totals)])).toEqual([
      ['code:0', 100],
      ['created', 100],
      ['upgrade', 1200],
    ]);
  });

  it('leave a run’s total', () => {
    expect(
      runBilledTotal({
        total: totals({ calls: 2, inputTokens: 300, countedCostMicros: 9 }),
        parts: [
          part({ inputTokens: 100, countedCostMicros: 9 }),
          part({ inputTokens: 200, source: 'sdk_upgrade' }),
        ],
      })
    ).toEqual(totals({ inputTokens: 100, countedCostMicros: 9 }));
  });
});

describe('stepRows', () => {
  it('names the routine’s own steps and rolls what it created into one row', () => {
    const rows = stepRows(
      summary({
        steps: [
          {
            ...totals({ countedCostMicros: 30 }),
            routineId: ROUTINE,
            runs: 214,
            source: 'code',
            step: 0,
          },
          {
            ...totals({ countedCostMicros: 50 }),
            routineId: ROUTINE,
            runs: 61,
            source: 'ask_ai',
          },
          // A created routine's two steps share its runs.
          {
            ...totals({ countedCostMicros: 5 }),
            routineId: CHILD,
            runs: 10,
            source: 'code',
            step: 0,
          },
          {
            ...totals({ countedCostMicros: 7 }),
            routineId: CHILD,
            runs: 8,
            source: 'ask_ai',
          },
          {
            ...totals({ countedCostMicros: 1 }),
            routineId: OTHER_CHILD,
            runs: 3,
            source: 'code',
            step: 0,
          },
        ],
      }),
      ROUTINE,
      STEPS
    );
    expect(rows.map((row) => row.label)).toEqual([
      { kind: 'code', index: 0, title: 'Triage the thread' },
      { kind: 'askAi', index: 1, title: 'Reply or plan a follow-up' },
      { kind: 'created', routines: 2 },
    ]);
    // Runs are counted per step, so the created row can't say how many.
    expect(rows[2]?.runs).toBeUndefined();
    expect(rows[2]?.totals.countedCostMicros).toBe(13);
  });

  it('leaves the created row out when nothing it created spent', () => {
    expect(stepRows(summary({}), ROUTINE, STEPS)).toEqual([]);
  });
});

describe('modelRows', () => {
  it('sums each model, puts web searches apart and sorts dearest first', () => {
    const rows = modelRows(
      [
        {
          ...totals({ countedCostMicros: 2 }),
          feature: 'routine',
          model: 'haiku',
        },
        {
          ...totals({ countedCostMicros: 9 }),
          feature: 'web_search',
          model: 'sonnet',
        },
        {
          ...totals({ countedCostMicros: 3 }),
          feature: 'agent',
          model: 'haiku',
        },
      ],
      { kind: 'allowance', includedCents: 2000 }
    );
    expect(
      rows.map((row) => [row.model, row.totals.countedCostMicros])
    ).toEqual([
      [null, 9],
      ['haiku', 5],
    ]);
  });
});

describe('chartDays', () => {
  it('lists every day of the window with each source and the runs started', () => {
    const days = chartDays(
      summary({
        days: [
          {
            ...totals({ countedCostMicros: 4 }),
            day: '2026-11-02',
            direct: true,
            source: 'ask_ai',
          },
          {
            ...totals({ countedCostMicros: 2 }),
            day: '2026-11-02',
            direct: false,
            source: 'code',
          },
          // Never billed, so not drawn.
          {
            ...totals({ inputTokens: 900 }),
            day: '2026-11-03',
            direct: true,
            source: 'sdk_upgrade',
          },
        ],
      }),
      [
        run(new Date(2026, 10, 2, 9)),
        run(new Date(2026, 10, 2, 18)),
        // Before the window.
        run(new Date(2026, 9, 31, 9)),
      ]
    );
    expect(days.map((day) => day.day)).toEqual([
      '2026-11-01',
      '2026-11-02',
      '2026-11-03',
    ]);
    expect(days[1]?.usage.askAi.countedCostMicros).toBe(4);
    expect(days[1]?.usage.created.countedCostMicros).toBe(2);
    expect(days[1]?.runs).toBe(2);
    expect(days[2]?.usage.code).toEqual(NO_USAGE);
  });

  it('is empty for an empty window', () => {
    const at = new Date(2026, 10, 1).toISOString();
    expect(chartDays(summary({ from: at, to: at }), [])).toEqual([]);
  });
});

describe('chartBars', () => {
  const window = (days: number) =>
    chartDays(
      summary({
        from: new Date(2026, 5, 1).toISOString(),
        to: new Date(2026, 5, 1 + days).toISOString(),
        days: [
          {
            ...totals({ countedCostMicros: 3 }),
            day: '2026-06-02',
            direct: true,
            source: 'code',
          },
          {
            ...totals({ countedCostMicros: 4 }),
            day: '2026-06-08',
            direct: true,
            source: 'code',
          },
        ],
      }),
      [run(new Date(2026, 5, 2, 9)), run(new Date(2026, 5, 8, 9))]
    );

  it('draws a bar a day for a month or less', () => {
    const { bars, span } = chartBars(window(31));
    expect(span).toBe(1);
    expect(bars).toHaveLength(31);
  });

  it('draws weeks for a longer window, at most 31 bars, the last shorter', () => {
    const { bars, span } = chartBars(window(180));
    expect(span).toBe(7);
    expect(bars).toHaveLength(26);
    expect(bars[0]?.usage.code.countedCostMicros).toBe(3);
    expect(bars[0]?.runs).toBe(1);
    expect(bars[0]?.end).toEqual(new Date(2026, 5, 7));
    expect(bars[1]?.date).toEqual(new Date(2026, 5, 8));
    expect(bars[1]?.usage.code.countedCostMicros).toBe(4);
    // 180 days: 25 whole weeks and a bar of five days.
    expect(bars.at(-1)?.end).toEqual(new Date(2026, 10, 27));
    expect(chartBars(window(400)).bars.length).toBeLessThanOrEqual(31);
  });
});

describe('windowRuns', () => {
  it('counts the window’s runs by how they ended', () => {
    const from = new Date(2026, 10, 1).toISOString();
    const to = new Date(2026, 10, 4).toISOString();
    expect(
      windowRuns(
        [
          run(new Date(2026, 10, 1, 9)),
          run(new Date(2026, 10, 2, 9), { success: false }),
          run(new Date(2026, 10, 3, 9), {
            skipped: { reason: 'not_met', probability: 0.1 },
          }),
          run(new Date(2026, 10, 5, 9)),
        ],
        from,
        to
      )
    ).toEqual({ all: 3, acted: 1, failed: 1, skipped: 1 });
  });
});

describe('runStepRows', () => {
  it('groups a run’s calls by step with the condition first', () => {
    const rows = runStepRows(
      {
        parts: [
          part({
            source: 'ask_ai',
            step: null,
            model: 'sonnet',
            countedCostMicros: 9,
          }),
          part({ step: 0, model: 'haiku', countedCostMicros: 3 }),
          part({ step: 0, model: 'sonnet', countedCostMicros: 2 }),
          part({ source: 'condition', step: null, countedCostMicros: 1 }),
        ],
      },
      STEPS
    );
    expect(rows.map((row) => row.label.kind)).toEqual([
      'condition',
      'code',
      'askAi',
    ]);
    expect(rows[1]?.models).toEqual(['haiku', 'sonnet']);
    expect(rows[1]?.totals.countedCostMicros).toBe(5);
    expect(rows[1]?.totals.calls).toBe(2);
  });
});

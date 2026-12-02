import type { AgentSessionEntity } from '@entity/types/entity';
import type {
  RoutineUsageSummary,
  RunUsage,
  RunUsagePart,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { addDays, format, startOfDay } from 'date-fns';
import { createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { RoutineUsage } from '../context/usage';
import type { HistoryRecord } from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import { NO_USAGE, type UsageWindow } from '../core/usage';
import { createDetailUsage } from './routine-detail-usage';
import { type HistoryMetadata, RoutineHistory } from './routine-history';

afterEach(cleanup);

vi.stubGlobal(
  'ResizeObserver',
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
);

if (typeof globalThis.PointerEvent === 'undefined') {
  class PointerEventPolyfill extends MouseEvent {
    pointerId: number;
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 0;
    }
  }
  globalThis.PointerEvent =
    PointerEventPolyfill as unknown as typeof PointerEvent;
}

/** A $20 allowance: 200,000 micro-dollars is 1%. */
const UNIT = { kind: 'allowance', includedCents: 2000 } as const;

function today(hours: number, minutes: number): string {
  const date = new Date();
  date.setHours(hours, minutes, 0, 0);
  return date.toISOString();
}

function spent(counted: number, patch: Partial<UsageTotals> = {}) {
  return {
    ...NO_USAGE,
    calls: 1,
    costMicros: counted,
    countedCostMicros: counted,
    inputTokens: 1000,
    outputTokens: 200,
    ...patch,
  };
}

const STEPS: StepDraft[] = [
  {
    id: 'step-triage',
    kind: 'code',
    title: 'Triage the thread',
    summary: '',
    source: '',
    knobs: [],
  },
  {
    id: 'step-reply',
    kind: 'agent',
    target: { kind: 'model', model: 'anthropic/claude-sonnet-5' },
    instructions: 'Reply or plan a follow-up',
  },
];

const TRIAGE: HistoryRecord = {
  id: 'run-triage',
  revision: 3,
  startedAt: today(9, 14),
  endedAt: today(9, 15),
  success: true,
  resource: { type: 'agent', id: 'session-triage' },
  steps: [
    { path: '0', kind: 'code', calls: [], callsTruncated: false },
    { path: '1', kind: 'agent', toolCalls: 9 },
  ],
  created: [{ id: 'routine-follow-up', name: 'Follow up on the invoice' }],
};

const FAILED: HistoryRecord = {
  id: 'run-failed',
  revision: 3,
  startedAt: today(8, 31),
  endedAt: today(8, 32),
  success: false,
  error: 'The CRM isn’t connected',
  steps: [
    {
      path: '0',
      kind: 'code',
      calls: [],
      callsTruncated: false,
      error: 'The CRM isn’t connected',
    },
  ],
};

const SKIPPED: HistoryRecord = {
  id: 'run-skipped',
  startedAt: today(7, 50),
  endedAt: today(7, 50),
  success: true,
  skipped: { reason: 'not_met', probability: 0.12 },
};

function part(counted: number, patch: Partial<RunUsagePart>): RunUsagePart {
  return {
    ...spent(counted),
    feature: 'routine',
    model: 'anthropic/claude-haiku-4-5',
    source: 'code',
    step: 0,
    ...patch,
  };
}

const RUNS: Record<string, RunUsage> = {
  'run-triage': {
    runId: 'run-triage',
    partial: false,
    total: spent(56_000, { calls: 4 }),
    followUp: spent(8_000),
    parts: [
      part(36_000, {
        source: 'ask_ai',
        step: null,
        model: 'anthropic/claude-sonnet-5',
      }),
      part(20_000, { calls: 3 }),
    ],
  },
  // Its condition check: 0.02%.
  'run-skipped': {
    runId: 'run-skipped',
    partial: false,
    total: spent(4_000),
    followUp: NO_USAGE,
    parts: [part(4_000, { source: 'condition', step: null })],
  },
  'run-failed': {
    runId: 'run-failed',
    partial: false,
    total: spent(1_000),
    followUp: NO_USAGE,
    parts: [part(1_000, {})],
  },
};

type Bound = { partial?: boolean; shortened?: boolean };

function summary(window: UsageWindow, bound: Bound = {}): RoutineUsageSummary {
  const start = startOfDay(new Date());
  // The last 7 days spent 1.0%; the last 30, 6.4%.
  const total = window === '7d' ? 200_000 : 1_280_000;
  return {
    from: addDays(start, window === '7d' ? -6 : -29).toISOString(),
    to: addDays(start, 1).toISOString(),
    total: spent(total),
    routines: [
      { routineId: 'routine-1', ...spent(total - 100_000) },
      { routineId: 'routine-follow-up', ...spent(100_000) },
      { routineId: 'routine-gone', ...spent(10_000) },
    ],
    steps: [
      {
        routineId: 'routine-1',
        source: 'code',
        step: 0,
        runs: 2,
        ...spent(total / 2),
      },
      {
        routineId: 'routine-1',
        source: 'ask_ai',
        step: null,
        runs: 1,
        ...spent(total / 2 - 100_000),
      },
    ],
    models: [
      {
        feature: 'routine',
        model: 'anthropic/claude-sonnet-5',
        ...spent(total),
      },
    ],
    days: [
      {
        day: format(start, 'yyyy-MM-dd'),
        direct: true,
        source: 'code',
        ...spent(total),
      },
    ],
    runs: [
      { runId: 'run-triage', ...spent(56_000) },
      { runId: 'run-failed', ...spent(1_000) },
    ],
    runsTruncated: false,
    shortened: bound.shortened ?? false,
    partial: bound.partial ?? false,
  };
}

function fakeUsage(bound: Bound = {}): RoutineUsage {
  return {
    unit: () => UNIT,
    periodStart: () => undefined,
    summary: (window) => () => ({
      status: 'ready',
      value: summary(window(), bound),
    }),
    run: (runId) => () => {
      const usage = RUNS[runId()];
      return usage ? { status: 'ready', value: usage } : { status: 'pending' };
    },
  };
}

function metadata(id: string): () => HistoryMetadata {
  const entity: AgentSessionEntity = {
    id,
    name: 'Invoice is overdue',
    ownerId: 'owner',
    updatedAt: '2026-11-30T12:00:00Z',
    type: 'agent_session',
    botId: 'bot',
    status: 'idle',
  };
  return () => ({ status: 'ready', entity });
}

function renderPage(options: { usage?: boolean } & Bound = {}) {
  const onOpenRoutine = vi.fn();
  const [usageOn, setUsageOn] = createSignal(options.usage !== false);
  render(() => {
    const [view, setView] = createStore({
      window: '30d' as UsageWindow,
      summaryOpen: false,
    });
    const parts = createDetailUsage(fakeUsage(options), {
      routineId: () => 'routine-1',
      routineName: () => 'Vendor inbox autopilot',
      steps: () => STEPS,
      stepsOf: () => STEPS,
      records: () => [TRIAGE, FAILED, SKIPPED],
      created: () => [
        {
          id: 'routine-follow-up',
          name: 'Follow up on the invoice',
          detail: 'Tomorrow at 9:00 AM',
        },
      ],
      window: () => view.window,
      onWindow: (window) => setView('window', window),
      summaryOpen: () => view.summaryOpen,
      onSummaryOpen: (open) => setView('summaryOpen', open),
      onOpenRoutine,
      sheet: false,
    });
    return (
      <>
        <parts.OverviewChip onOpen={() => setView('summaryOpen', true)} />
        <RoutineHistory
          records={[TRIAGE, FAILED, SKIPPED]}
          isPending={false}
          splits
          stepsOf={() => STEPS}
          createChatMetadata={metadata}
          createAgentMetadata={metadata}
          onOpen={vi.fn()}
          usage={usageOn() ? parts.history : undefined}
        />
      </>
    );
  });
  return { onOpenRoutine, setUsageOn };
}

function runs() {
  return within(screen.getByRole('list', { name: 'Routine runs' }));
}

describe('routine usage', () => {
  it('says what the last 30 days spent on the Overview, and opens the summary', () => {
    renderPage();
    const chip = screen.getByRole('button', {
      name: /AI usage in the last 30 days: 6.4% of allowance/,
    });
    expect(chip.textContent).toContain('6.4% of allowance · 30d');
    expect(screen.queryByRole('heading', { name: 'Usage summary' })).toBeNull();
    fireEvent.click(chip);
    expect(screen.getByRole('heading', { name: 'Usage summary' })).toBeTruthy();
  });

  it('gives each run its share, small ones as <0.01%, skipped ones their condition check', () => {
    renderPage();
    expect(
      within(
        runs().getByRole('listitem', { name: 'Invoice is overdue' })
      ).getByText('0.28%')
    ).toBeTruthy();
    expect(
      within(
        runs().getByRole('listitem', { name: 'Triage the thread' })
      ).getByText('<0.01%')
    ).toBeTruthy();
    const skipped = runs()
      .getAllByRole('listitem')
      .find((item) => item.textContent?.includes('Condition not met'));
    expect(skipped).toBeTruthy();
    // Beside its "12% likely yes", which is the condition's, not usage.
    expect(within(skipped as HTMLElement).getByText('0.02%')).toBeTruthy();
  });

  it('opens a run’s usage by step and model from its header', async () => {
    renderPage();
    fireEvent.click(
      screen.getByRole('button', {
        name: 'AI usage of this run: 0.28% of allowance',
      })
    );
    const dialog = await screen.findByRole('dialog');
    const details = within(dialog);
    expect(details.getByText('of your monthly allowance')).toBeTruthy();
    expect(details.getByText('By step')).toBeTruthy();
    expect(details.getByText(/Code · 3 macro\.ai calls/)).toBeTruthy();
    expect(details.getByText(/9 tool calls/)).toBeTruthy();
    expect(details.getByText('Follow-up chat after the run')).toBeTruthy();
    expect(details.getByText('0.04%, not counted')).toBeTruthy();
    expect(
      details.getByText(
        'Routines this run created bill to Vendor inbox autopilot when they run, not to this run.'
      )
    ).toBeTruthy();
  });

  it('pins the summary above the runs and switches its window', () => {
    renderPage();
    const pinned = screen.getByRole('button', { name: /Usage summary/ });
    expect(pinned.textContent).toContain('30 days');
    expect(pinned.textContent).toContain('6.4%');
    fireEvent.click(pinned);
    expect(pinned.getAttribute('aria-current')).toBe('true');
    expect(screen.getByText('Total usage')).toBeTruthy();
    // The whole total over the acted runs, said as such: one acted run of
    // three, which spent far less on its own.
    const perActed = screen
      .getByText('Total per acted run')
      .closest('div') as HTMLElement;
    expect(perActed.textContent).toContain('6.4%');
    expect(perActed.textContent).toContain('2.1% over all its runs');
    fireEvent.click(screen.getByText('7d', { exact: true }));
    expect(
      screen.getByRole('radio', { name: '7d', checked: true })
    ).toBeTruthy();
    expect(pinned.textContent).toContain('7 days');
    expect(pinned.textContent).toContain('1.0%');
  });

  it('lists the routines it created, deleted ones too, and opens them', () => {
    const { onOpenRoutine } = renderPage();
    fireEvent.click(screen.getByRole('button', { name: /Usage summary/ }));
    expect(screen.getByText('Deleted routine')).toBeTruthy();
    const created = screen
      .getByRole('heading', { name: 'Routines it created' })
      .closest('section') as HTMLElement;
    fireEvent.click(
      within(created).getByRole('button', { name: /Follow up on the invoice/ })
    );
    expect(onOpenRoutine).toHaveBeenCalledWith('routine-follow-up');
  });

  it('opens a heavy run in place of the summary', () => {
    renderPage();
    fireEvent.click(screen.getByRole('button', { name: /Usage summary/ }));
    const heaviest = screen
      .getByRole('heading', { name: 'Heaviest runs' })
      .closest('section') as HTMLElement;
    fireEvent.click(
      within(heaviest).getByRole('button', { name: /Triage the thread/ })
    );
    expect(screen.queryByText('Total usage')).toBeNull();
    expect(
      within(screen.getByRole('region', { name: 'Run details' })).getAllByText(
        'The CRM isn’t connected'
      ).length
    ).toBeGreaterThan(0);
  });

  it('marks totals a lower bound when its created routines outrun a read', () => {
    renderPage({ partial: true });
    const chip = screen.getByRole('button', {
      name: /AI usage in the last 30 days: ≥6.4% of allowance/,
    });
    expect(chip.textContent).toContain('≥6.4% of allowance · 30d');
    const pinned = screen.getByRole('button', { name: /Usage summary/ });
    expect(pinned.textContent).toContain('≥6.4%');
    fireEvent.click(pinned);
    expect(
      screen.getByText(
        'At least this much: the routines it created are more than one read covers.'
      )
    ).toBeTruthy();
    const total = screen.getByText('Total usage').closest('div') as HTMLElement;
    expect(total.textContent).toContain('≥6.4%');
  });

  it('marks a total a lower bound when its read starts later than its window', () => {
    renderPage({ shortened: true });
    const chip = screen.getByRole('button', {
      name: /AI usage in the last 30 days: ≥6.4% of allowance/,
    });
    expect(chip.textContent).toContain('≥6.4% of allowance · 30d');
    const pinned = screen.getByRole('button', { name: /Usage summary/ });
    expect(pinned.textContent).toContain('≥6.4%');
    fireEvent.click(pinned);
    expect(
      screen.getByText(/^Since .*: earlier usage is more than one read covers$/)
    ).toBeTruthy();
    const total = screen.getByText('Total usage').closest('div') as HTMLElement;
    expect(total.textContent).toContain('≥6.4%');
  });

  it('adds and drops each run’s share as usage turns on and off', () => {
    const { setUsageOn } = renderPage({ usage: false });
    expect(screen.queryByText('0.28%')).toBeNull();
    setUsageOn(true);
    expect(screen.getByText('0.28%')).toBeTruthy();
    setUsageOn(false);
    expect(screen.queryByText('0.28%')).toBeNull();
  });

  it('shows no usage while it is off', () => {
    renderPage({ usage: false });
    expect(screen.queryByRole('button', { name: /Usage summary/ })).toBeNull();
    expect(screen.queryByText('0.28%')).toBeNull();
    expect(
      screen.queryByRole('button', { name: /AI usage of this run/ })
    ).toBeNull();
  });
});

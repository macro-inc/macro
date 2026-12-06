import type { AgentSessionEntity, ChatEntity } from '@entity/types/entity';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createResource, createSignal, Suspense } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  HistoryCall,
  HistoryRecord,
  HistoryResource,
} from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import { toHistoryRecord } from '../queries/run-resource';
import { type HistoryMetadata, RoutineHistory } from './routine-history';

afterEach(cleanup);

// This jsdom build has no PointerEvent; the list tells presses apart by
// `pointerId`, so the stand-in carries it.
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

/** Today at a time, so the list files it under Today. */
function today(hours: number, minutes: number, seconds = 0): string {
  const date = new Date();
  date.setHours(hours, minutes, seconds, 0);
  return date.toISOString();
}

function call(
  operation: string,
  label: string,
  overrides: Partial<HistoryCall> = {}
): HistoryCall {
  return {
    operation,
    label,
    write: false,
    status: 'completed',
    startedMs: 0,
    durationMs: 20,
    ...overrides,
  };
}

const READS = [
  ...Array.from({ length: 20 }, (_, index) =>
    call('email.getMessage', 'Get Message', { startedMs: index * 10 })
  ),
  ...Array.from({ length: 8 }, (_, index) =>
    call('email.listThreads', 'List Threads', { startedMs: 300 + index * 10 })
  ),
];

/** Many reads, a few writes, then Ask AI, and a routine it created. */
const TRIAGE: HistoryRecord = {
  id: 'run-triage',
  revision: 3,
  startedAt: today(9, 14),
  endedAt: today(9, 14, 38),
  success: true,
  resource: { type: 'agent', id: 'session-triage' },
  steps: [
    {
      path: '0',
      kind: 'code',
      calls: [
        ...READS,
        call('email.addLabel', 'Add Label', { write: true, startedMs: 500 }),
        call('email.createDraft', 'Create Draft', {
          write: true,
          startedMs: 600,
        }),
      ],
      callsTruncated: false,
      output: { important: true, vendor: 'Supplies' },
    },
    { path: '1', kind: 'agent' },
  ],
  created: [{ id: 'routine-follow-up', name: 'Follow up on the invoice' }],
};

/** A code step whose write wasn't allowed. */
const FAILED: HistoryRecord = {
  id: 'run-failed',
  revision: 3,
  startedAt: today(8, 31),
  endedAt: today(8, 31, 2),
  success: false,
  error: 'The CRM isn’t connected',
  steps: [
    {
      path: '0',
      kind: 'code',
      calls: [
        call('email.getMessage', 'Get Message'),
        call('crm.updateDeal', 'Update Deal', {
          write: true,
          status: 'refused',
          startedMs: 40,
        }),
      ],
      callsTruncated: false,
      error: 'The CRM isn’t connected',
    },
  ],
};

function skipped(id: string, minute: number): HistoryRecord {
  return {
    id,
    startedAt: today(7, minute),
    endedAt: today(7, minute, 1),
    success: true,
    skipped: { reason: 'not_met', probability: 0.12 },
  };
}
const SKIPS = [
  skipped('skip-1', 50),
  skipped('skip-2', 40),
  skipped('skip-3', 30),
  skipped('skip-4', 20),
];

/** A run that only asked AI, from before runs recorded their steps. */
const ASK_ONLY = toHistoryRecord({
  id: 'run-ask',
  resource_id: 'chat-ask',
  result: null,
  start_time: today(6, 5),
  end_time: today(6, 5, 20),
  is_success: true,
});

const PLANNED: StepDraft[] = [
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
    target: { kind: 'model', model: 'model' },
    instructions: 'Reply or plan a follow-up\nKeep it short.',
  },
];

function entity(
  resource: HistoryResource,
  name: string
): ChatEntity | AgentSessionEntity {
  const base = {
    id: resource.id,
    name,
    ownerId: 'owner',
    updatedAt: '2026-11-30T12:00:00Z',
  };
  return resource.type === 'agent'
    ? { ...base, type: 'agent_session', botId: 'bot', status: 'idle' }
    : { ...base, type: 'chat' };
}

const NAMES: Record<string, string> = {
  'session-triage': 'Invoice is overdue',
  'chat-ask': 'Weekly digest',
};

function sources() {
  const ready =
    (type: HistoryResource['type']) => (id: string) => (): HistoryMetadata => ({
      status: 'ready',
      entity: entity({ type, id }, NAMES[id] ?? ''),
    });
  return {
    createChatMetadata: vi.fn(ready('chat')),
    createAgentMetadata: vi.fn(ready('agent')),
    onOpen: vi.fn(),
  };
}

function row(name: string | RegExp) {
  return screen.getByRole('listitem', { name });
}
function rowButton(name: string | RegExp) {
  return within(row(name)).getByRole('button');
}
function details() {
  return within(screen.getByRole('region', { name: 'Run details' }));
}
function runs() {
  return within(screen.getByRole('list', { name: 'Routine runs' }));
}
function rowNames() {
  return runs()
    .getAllByRole('listitem')
    .map((item) => item.getAttribute('aria-label'));
}

function renderHistory(
  records: HistoryRecord[],
  overrides: Partial<Parameters<typeof RoutineHistory>[0]> = {}
) {
  const source = sources();
  render(() => (
    <RoutineHistory
      {...source}
      records={records}
      isPending={false}
      splits
      stepsOf={(record) => (record.revision === 3 ? PLANNED : undefined)}
      describeTrigger={(record) =>
        record.skipped ? 'New email received' : undefined
      }
      {...overrides}
    />
  ));
  return source;
}

describe('runs list', () => {
  it('names each run and says in a line what it did', () => {
    renderHistory([TRIAGE, FAILED, ...SKIPS, ASK_ONLY]);
    const triage = within(row('Invoice is overdue'));
    expect(
      triage.getByText(
        'Add label, Create draft, Asked AI, Created Follow up on the invoice'
      )
    ).toBeTruthy();
    // A run without a conversation is named by its first step.
    const failed = within(row('Triage the thread'));
    expect(failed.getByText('The CRM isn’t connected').className).toContain(
      'text-failure'
    );
    expect(within(row('Weekly digest')).getByText('Asked AI')).toBeTruthy();
  });

  it('folds skips after the first and lists them on request', () => {
    renderHistory([TRIAGE, ...SKIPS, ASK_ONLY]);
    expect(rowNames()).toEqual([
      'Invoice is overdue',
      'New email received',
      '3 more skipped',
      'Weekly digest',
    ]);
    expect(
      within(row('New email received')).getByText(
        'Condition not met · 12% likely yes'
      )
    ).toBeTruthy();
    const more = rowButton('3 more skipped');
    expect(more.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(more);
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(rowNames()).toEqual([
      'Invoice is overdue',
      'New email received',
      '3 more skipped',
      'New email received',
      'New email received',
      'New email received',
      'Weekly digest',
    ]);
    fireEvent.click(more);
    expect(rowNames()).toHaveLength(4);
  });

  it('keeps the chosen run in place, above the fold, when a newer skip arrives', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const [records, setRecords] = createSignal<HistoryRecord[]>([
      TRIAGE,
      skip2!,
      skip3!,
      skip4!,
      ASK_ONLY,
    ]);
    render(() => (
      <RoutineHistory
        {...source}
        records={records()}
        isPending={false}
        describeTrigger={(record) =>
          record.skipped ? 'New email received' : undefined
        }
      />
    ));
    const more = rowButton('2 more skipped');
    const chosen = within(runs().getAllByRole('listitem')[1]!).getByRole(
      'button'
    );
    fireEvent.click(chosen);
    // The newer skip leads now; the chosen one stays listed under it, and
    // the older skips stay folded on the same row.
    setRecords([TRIAGE, skip1!, skip2!, skip3!, skip4!, ASK_ONLY]);
    expect(rowNames()).toHaveLength(5);
    expect(runs().getAllByRole('listitem')[2]!.contains(chosen)).toBe(true);
    expect(chosen.getAttribute('aria-current')).toBe('true');
    expect(rowButton('2 more skipped')).toBe(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
  });

  it('keeps a closed fold closed, and its row, when a newer skip arrives', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const [records, setRecords] = createSignal<HistoryRecord[]>([
      TRIAGE,
      skip2!,
      skip3!,
      skip4!,
      ASK_ONLY,
    ]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('2 more skipped');
    fireEvent.click(more);
    // Choose a run inside it, then close it from its row.
    fireEvent.click(
      within(runs().getAllByRole('listitem')[3]!).getByRole('button')
    );
    more.focus();
    fireEvent.click(more);
    expect(rowNames()).toHaveLength(4);
    // The newer skip moves into the fold; it stays closed, on the same row.
    setRecords([TRIAGE, skip1!, skip2!, skip3!, skip4!, ASK_ONLY]);
    expect(rowButton('3 more skipped')).toBe(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
    expect(rowNames()).toHaveLength(4);
    expect(document.activeElement).toBe(more);
  });

  it('keeps the focused run in place when newer skips arrive', () => {
    const source = sources();
    const [skip1, skip2, skip3] = SKIPS;
    const [records, setRecords] = createSignal<HistoryRecord[]>([
      TRIAGE,
      skip2!,
      skip3!,
      ASK_ONLY,
    ]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const focused = within(runs().getAllByRole('listitem')[2]!).getByRole(
      'button'
    );
    focused.focus();
    // Three skips in a row would fold the older two; the focused one holds
    // them listed instead.
    setRecords([TRIAGE, skip1!, skip2!, skip3!, ASK_ONLY]);
    expect(rowNames()).toHaveLength(5);
    expect(screen.queryByRole('listitem', { name: /more skipped/ })).toBeNull();
    expect(document.activeElement).toBe(focused);
  });

  it('keeps the chosen run when newer runs push it past the page', () => {
    const source = sources();
    const run = (index: number): HistoryRecord => ({
      ...ASK_ONLY,
      id: `run-${index}`,
      resource: { type: 'chat' as const, id: `chat-${index}` },
    });
    const [records, setRecords] = createSignal(
      Array.from({ length: 50 }, (_, index) => run(index + 1))
    );
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const last = within(runs().getAllByRole('listitem')[49]!).getByRole(
      'button'
    );
    fireEvent.click(last);
    setRecords([run(0), ...records()]);
    expect(runs().getAllByRole('listitem')).toHaveLength(51);
    expect(last.isConnected).toBe(true);
    expect(last.getAttribute('aria-current')).toBe('true');
  });

  it('moves focus to the first run the last page adds', () => {
    renderHistory(
      Array.from({ length: 51 }, (_, index) => ({
        ...ASK_ONLY,
        id: `run-${index}`,
        resource: { type: 'chat' as const, id: `chat-${index}` },
      }))
    );
    const loadMore = screen.getByRole('button', { name: 'Load more runs' });
    loadMore.focus();
    fireEvent.click(loadMore);
    expect(loadMore.isConnected).toBe(false);
    expect(document.activeElement).toBe(
      within(runs().getAllByRole('listitem')[50]!).getByRole('button')
    );
  });

  it('keeps a focused run above a closed fold when a newer skip arrives', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const [records, setRecords] = createSignal<HistoryRecord[]>([
      TRIAGE,
      skip2!,
      skip3!,
      skip4!,
      ASK_ONLY,
    ]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('2 more skipped');
    fireEvent.click(more);
    fireEvent.click(more);
    const focused = within(runs().getAllByRole('listitem')[1]!).getByRole(
      'button'
    );
    focused.focus();
    setRecords([TRIAGE, skip1!, skip2!, skip3!, skip4!, ASK_ONLY]);
    expect(document.activeElement).toBe(focused);
    expect(rowButton('2 more skipped')).toBe(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
    expect(rowNames()).toHaveLength(5);
  });

  it('keeps a focused fold on its row as newer runs push its runs past the page', () => {
    const source = sources();
    const run = (index: number): HistoryRecord => ({
      ...ASK_ONLY,
      id: `run-${index}`,
      resource: { type: 'chat' as const, id: `chat-${index}` },
    });
    const ran = Array.from({ length: 46 }, (_, index) => run(index + 3));
    const [records, setRecords] = createSignal([...ran, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('3 more skipped');
    more.focus();
    setRecords([run(2), ...ran, ...SKIPS]);
    // The oldest skip is past the page now; the fold keeps its row and focus.
    expect(rowButton('2 more skipped')).toBe(more);
    expect(document.activeElement).toBe(more);
    expect(screen.getByRole('button', { name: 'Load more runs' })).toBeTruthy();
    setRecords([run(1), run(2), ...ran, ...SKIPS]);
    expect(rowButton('1 more skipped')).toBe(more);
    // The page holds the fold's newest run rather than drop the row.
    setRecords([run(0), run(1), run(2), ...ran, ...SKIPS]);
    expect(rowButton('1 more skipped')).toBe(more);
    expect(document.activeElement).toBe(more);
  });

  it('keeps a focused fold on its row when a late run splits its skips', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const ran = Array.from({ length: 48 }, (_, index) => ({
      ...ASK_ONLY,
      id: `run-${index}`,
      resource: { type: 'chat' as const, id: `chat-${index}` },
    }));
    const [records, setRecords] = createSignal([
      ...ran,
      skip1!,
      skip2!,
      skip3!,
      skip4!,
    ]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('1 more skipped');
    more.focus();
    // A run that started between the first two skips finishes late.
    const late = { ...ASK_ONLY, id: 'run-late', startedAt: today(7, 45) };
    setRecords([...ran, skip1!, late, skip2!, skip3!, skip4!]);
    expect(rowButton('1 more skipped')).toBe(more);
    expect(document.activeElement).toBe(more);
  });

  it('holds the rows still from a press until its click lands', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('3 more skipped');
    const before = rowNames();
    fireEvent.pointerDown(more, { pointerId: 1 });
    setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
    expect(rowNames()).toEqual(before);
    // A touch's click comes a moment after its release.
    fireEvent.pointerUp(more, { pointerId: 1 });
    expect(rowNames()).toEqual(before);
    fireEvent.click(more, { detail: 1 });
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(rowNames()).toHaveLength(before.length + 4);
    expect(rowButton('3 more skipped')).toBe(more);
  });

  it('lets the rows move once a released press brings no click', () => {
    vi.useFakeTimers();
    try {
      const source = sources();
      const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
      render(() => (
        <RoutineHistory {...source} records={records()} isPending={false} />
      ));
      const more = rowButton('3 more skipped');
      const before = rowNames();
      fireEvent.pointerDown(more, { pointerId: 1 });
      setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
      fireEvent.pointerUp(more, { pointerId: 1 });
      vi.advanceTimersByTime(999);
      expect(rowNames()).toEqual(before);
      vi.advanceTimersByTime(1);
      expect(rowNames()).toHaveLength(before.length + 1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps a press held while another pointer comes and goes', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('3 more skipped');
    const before = rowNames();
    fireEvent.pointerDown(more, { pointerId: 1 });
    setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
    fireEvent.pointerDown(document.body, { pointerId: 2 });
    fireEvent.pointerCancel(window, { pointerId: 2 });
    fireEvent.pointerUp(window, { pointerId: 2 });
    fireEvent.click(document.body, { detail: 1 });
    expect(rowNames()).toEqual(before);
    fireEvent.pointerUp(more, { pointerId: 1 });
    fireEvent.click(more, { detail: 1 });
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(rowButton('3 more skipped')).toBe(more);
  });

  it('keeps a press held while another pointer presses a row and lets go', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('3 more skipped');
    const triage = rowButton('Invoice is overdue');
    const before = rowNames();
    fireEvent.pointerDown(more, { pointerId: 1 });
    setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
    // A pen taps another row while the finger stays down.
    fireEvent.pointerDown(triage, { pointerId: 2 });
    fireEvent.pointerUp(triage, { pointerId: 2 });
    fireEvent.click(triage, { detail: 1 });
    expect(rowNames()).toEqual(before);
    // Another touch goes down in the list and is cancelled.
    fireEvent.pointerDown(triage, { pointerId: 3 });
    fireEvent.pointerCancel(triage, { pointerId: 3 });
    expect(rowNames()).toEqual(before);
    fireEvent.pointerUp(more, { pointerId: 1 });
    fireEvent.click(more, { detail: 1 });
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(rowButton('3 more skipped')).toBe(more);
  });

  it('lets a released press go only for a click of its own', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const more = rowButton('3 more skipped');
    const newerRuns = () =>
      rowNames().filter((name) => name === 'Invoice is overdue').length - 1;
    fireEvent.pointerDown(more, { pointerId: 1 });
    setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
    fireEvent.pointerUp(more, { pointerId: 1, clientX: 100, clientY: 300 });
    // A mouse clicks another row, and Space presses the fold's row, before
    // the touch's click arrives.
    fireEvent.click(rowButton('Invoice is overdue'), {
      detail: 1,
      clientX: 100,
      clientY: 200,
    });
    fireEvent.click(more, { detail: 0 });
    expect(newerRuns()).toBe(0);
    fireEvent.click(more, { detail: 1 });
    expect(newerRuns()).toBe(1);
    expect(rowButton('3 more skipped')).toBe(more);
  });

  it('lets a press go for a click moved onto a row nearby', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const before = rowNames();
    // A tap on the day's heading whose click the browser moves onto the run
    // under it.
    const heading = screen.getByText('Today');
    fireEvent.pointerDown(heading, { pointerId: 1 });
    setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
    fireEvent.pointerUp(heading, { pointerId: 1, clientX: 40, clientY: 100 });
    expect(rowNames()).toEqual(before);
    fireEvent.click(rowButton('Invoice is overdue'), {
      detail: 1,
      clientX: 44,
      clientY: 124,
    });
    expect(rowNames()).toHaveLength(before.length + 1);
  });

  it('keeps a touch held through a context menu another pointer opens', () => {
    vi.useFakeTimers();
    try {
      const source = sources();
      const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
      render(() => (
        <RoutineHistory {...source} records={records()} isPending={false} />
      ));
      const more = rowButton('3 more skipped');
      const before = rowNames();
      fireEvent.pointerDown(more, { pointerId: 2 });
      setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
      // The mouse opens a context menu elsewhere while the finger stays down.
      fireEvent(
        document.body,
        new PointerEvent('contextmenu', { pointerId: 1, bubbles: true })
      );
      vi.advanceTimersByTime(2000);
      expect(rowNames()).toEqual(before);
      fireEvent.pointerUp(more, { pointerId: 2 });
      fireEvent.click(more, { detail: 1 });
      expect(more.getAttribute('aria-expanded')).toBe('true');
      expect(rowButton('3 more skipped')).toBe(more);
    } finally {
      vi.useRealTimers();
    }
  });

  it('lets the rows move after a context menu takes the release', () => {
    vi.useFakeTimers();
    try {
      const source = sources();
      const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
      render(() => (
        <RoutineHistory {...source} records={records()} isPending={false} />
      ));
      const more = rowButton('3 more skipped');
      const before = rowNames();
      fireEvent.pointerDown(more, { pointerId: 1 });
      setRecords([{ ...TRIAGE, id: 'run-newer' }, TRIAGE, ...SKIPS]);
      fireEvent.contextMenu(more);
      vi.advanceTimersByTime(999);
      expect(rowNames()).toEqual(before);
      vi.advanceTimersByTime(1);
      expect(rowNames()).toHaveLength(before.length + 1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps focus on a filter as the runs refetch', () => {
    const source = sources();
    const [records, setRecords] = createSignal([TRIAGE, ...SKIPS]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    const skippedFilter = filters.getByRole('radio', { name: /^Skipped/ });
    skippedFilter.focus();
    setRecords([
      skipped('skip-0', 55),
      ...[TRIAGE, ...SKIPS].map((record) => ({ ...record })),
    ]);
    expect(document.activeElement).toBe(skippedFilter);
    expect(filters.getByRole('radio', { name: /^Skipped\s?5$/ })).toBe(
      skippedFilter
    );
  });

  it('keeps the rows still when focus leaves the list for Load more', () => {
    const source = sources();
    const [skip1, skip2, skip3] = SKIPS;
    const run = (index: number): HistoryRecord => ({
      ...ASK_ONLY,
      id: `run-${index}`,
      resource: { type: 'chat' as const, id: `chat-${index}` },
    });
    const newer = Array.from({ length: 48 }, (_, index) => run(index));
    const older = Array.from({ length: 10 }, (_, index) => run(100 + index));
    const [records, setRecords] = createSignal([
      ...newer,
      skip2!,
      skip3!,
      ...older,
    ]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const focused = within(runs().getAllByRole('listitem')[49]!).getByRole(
      'button'
    );
    focused.focus();
    setRecords([...newer, skip1!, skip2!, skip3!, ...older]);
    const shown = rowNames();
    // A press on Load more takes focus before its click lands; nothing may
    // move under the pointer in between.
    const loadMore = screen.getByRole('button', { name: 'Load more runs' });
    loadMore.focus();
    expect(rowNames()).toEqual(shown);
    expect(focused.isConnected).toBe(true);
    fireEvent.click(loadMore);
    expect(runs().getAllByRole('listitem')).toHaveLength(61);
  });

  it('moves focus to the closed fold the last page adds a run to', () => {
    const source = sources();
    const ran = Array.from({ length: 47 }, (_, index) => ({
      ...ASK_ONLY,
      id: `run-${index}`,
      resource: { type: 'chat' as const, id: `chat-${index}` },
    }));
    render(() => (
      <RoutineHistory
        {...source}
        records={[...ran, ...SKIPS]}
        isPending={false}
      />
    ));
    const more = rowButton('2 more skipped');
    fireEvent.click(more);
    fireEvent.click(more);
    const loadMore = screen.getByRole('button', { name: 'Load more runs' });
    loadMore.focus();
    fireEvent.click(loadMore);
    expect(rowButton('3 more skipped')).toBe(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(more);
  });

  it('closes a fold the page lists only part of', () => {
    const [skip1, skip2, skip3] = SKIPS;
    renderHistory([
      ...Array.from({ length: 48 }, (_, index) => ({
        ...ASK_ONLY,
        id: `run-${index}`,
        resource: { type: 'chat' as const, id: `chat-${index}` },
      })),
      skip1!,
      skip2!,
      skip3!,
    ]);
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    fireEvent.click(rowButton('1 more skipped'));
    // The last page lists the fold's other run and moves focus to it.
    fireEvent.click(screen.getByRole('button', { name: 'Load more runs' }));
    expect(document.activeElement).toBe(
      within(runs().getAllByRole('listitem')[51]!).getByRole('button')
    );
    fireEvent.click(filters.getByText('Skipped'));
    fireEvent.click(filters.getByText('All'));
    const more = rowButton('1 more skipped');
    expect(more.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
    expect(rowNames()).toHaveLength(50);
  });

  it('leaves the folds under All alone when focus moves through Skipped', () => {
    renderHistory([TRIAGE, ...SKIPS]);
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    fireEvent.click(filters.getByText('Skipped'));
    within(runs().getAllByRole('listitem')[3]!).getByRole('button').focus();
    fireEvent.click(filters.getByText('All'));
    expect(rowNames()).toEqual([
      'Invoice is overdue',
      'New email received',
      '3 more skipped',
    ]);
    expect(rowButton('3 more skipped').getAttribute('aria-expanded')).toBe(
      'false'
    );
  });

  it('opens the fold of a run chosen under Skipped', () => {
    renderHistory([TRIAGE, ...SKIPS]);
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    const more = rowButton('3 more skipped');
    fireEvent.click(more);
    fireEvent.click(more);
    fireEvent.click(filters.getByText('Skipped'));
    fireEvent.click(
      within(runs().getAllByRole('listitem')[3]!).getByRole('button')
    );
    fireEvent.click(filters.getByText('All'));
    expect(rowButton('3 more skipped').getAttribute('aria-expanded')).toBe(
      'true'
    );
    const oldest = within(runs().getAllByRole('listitem')[5]!).getByRole(
      'button'
    );
    expect(oldest.getAttribute('aria-current')).toBe('true');
  });

  it('keeps the fold a choice under Skipped opened as focus moves into it', () => {
    renderHistory([TRIAGE, ...SKIPS]);
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    fireEvent.click(filters.getByText('Skipped'));
    fireEvent.click(
      within(runs().getAllByRole('listitem')[3]!).getByRole('button')
    );
    fireEvent.click(filters.getByText('All'));
    const more = rowButton('3 more skipped');
    const before = rowNames();
    const first = within(runs().getAllByRole('listitem')[3]!).getByRole(
      'button'
    );
    first.focus();
    expect(rowNames()).toEqual(before);
    expect(rowButton('3 more skipped')).toBe(more);
    expect(more.getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(first);
  });

  it('keeps a run chosen under Skipped listed as newer skips fold', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const [records, setRecords] = createSignal([TRIAGE, skip3!, skip4!]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    fireEvent.click(filters.getByText('Skipped'));
    fireEvent.click(
      within(runs().getAllByRole('listitem')[1]!).getByRole('button')
    );
    fireEvent.click(filters.getByText('All'));
    setRecords([TRIAGE, skip1!, skip2!, skip3!, skip4!]);
    const items = runs().getAllByRole('listitem');
    expect(items).toHaveLength(5);
    expect(
      within(items[4]!).getByRole('button').getAttribute('aria-current')
    ).toBe('true');
  });

  it('leaves a closed fold closed when a run above it is chosen under Skipped', () => {
    const source = sources();
    const [skip1, skip2, skip3, skip4] = SKIPS;
    const [records, setRecords] = createSignal([TRIAGE, skip1!, skip2!]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={false} />
    ));
    within(runs().getAllByRole('listitem')[2]!).getByRole('button').focus();
    setRecords([TRIAGE, skip1!, skip2!, skip3!, skip4!]);
    const more = rowButton('2 more skipped');
    fireEvent.click(more);
    fireEvent.click(more);
    expect(more.getAttribute('aria-expanded')).toBe('false');
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    fireEvent.click(filters.getByText('Skipped'));
    fireEvent.click(
      within(runs().getAllByRole('listitem')[1]!).getByRole('button')
    );
    fireEvent.click(filters.getByText('All'));
    expect(rowNames()).toHaveLength(4);
    expect(rowButton('2 more skipped').getAttribute('aria-expanded')).toBe(
      'false'
    );
    expect(
      within(runs().getAllByRole('listitem')[2]!)
        .getByRole('button')
        .getAttribute('aria-current')
    ).toBe('true');
  });

  it('filters by how runs ended, with a count on each filter', () => {
    renderHistory([TRIAGE, FAILED, ...SKIPS, ASK_ONLY]);
    const filters = within(
      screen.getByRole('radiogroup', { name: 'Show runs' })
    );
    expect(filters.getByRole('radio', { name: /^Acted\s?2$/ })).toBeTruthy();
    expect(filters.getByRole('radio', { name: /^Skipped\s?4$/ })).toBeTruthy();
    fireEvent.click(filters.getByText('Failed'));
    expect(rowNames()).toEqual(['Triage the thread']);
    // The failed run is the one shown beside the list.
    expect(details().getByRole('heading', { name: 'Triage the thread' }));

    // Skipped asks for skips, so none fold.
    fireEvent.click(filters.getByText('Skipped'));
    expect(rowNames()).toEqual(Array(4).fill('New email received'));

    fireEvent.click(filters.getByText('All'));
    expect(rowNames()).toHaveLength(5);
  });

  it('says when no run matches a filter', () => {
    renderHistory([TRIAGE]);
    fireEvent.click(screen.getByText('Failed'));
    expect(screen.getByRole('status').textContent).toBe(
      'No runs match this filter.'
    );
  });

  it('loads bounded pages without fetching hidden conversations', () => {
    const source = sources();
    const [pending, setPending] = createSignal(true);
    const [records, setRecords] = createSignal<HistoryRecord[]>([]);
    render(() => (
      <RoutineHistory {...source} records={records()} isPending={pending()} />
    ));
    expect(screen.getByRole('status', { name: 'Loading runs' })).toBeTruthy();
    setPending(false);
    expect(screen.getByRole('status').textContent).toBe('No runs yet.');
    setRecords(
      Array.from({ length: 51 }, (_, index) => ({
        ...ASK_ONLY,
        id: `run-${index}`,
        resource: { type: 'chat' as const, id: `chat-${index}` },
      }))
    );
    expect(runs().getAllByRole('listitem')).toHaveLength(50);
    // The list's 50 rows, and the run shown beside it.
    expect(source.createChatMetadata).toHaveBeenCalledTimes(51);
    fireEvent.click(screen.getByRole('button', { name: 'Load more runs' }));
    expect(runs().getAllByRole('listitem')).toHaveLength(51);
    expect(screen.queryByRole('button', { name: 'Load more runs' })).toBeNull();
  });

  it('groups runs under the day they started', () => {
    const yesterday = new Date();
    yesterday.setDate(yesterday.getDate() - 1);
    renderHistory([TRIAGE, { ...FAILED, startedAt: yesterday.toISOString() }]);
    const list = screen.getByRole('list', { name: 'Routine runs' });
    expect(
      [...list.children].map(
        (child) => child.getAttribute('aria-label') ?? child.textContent
      )
    ).toEqual([
      'Today',
      'Invoice is overdue',
      'Yesterday',
      'Triage the thread',
    ]);
  });

  it('keeps loading and unavailable conversations to their own rows', () => {
    const source = sources();
    const [metadata, setMetadata] = createSignal<HistoryMetadata>({
      status: 'pending',
    });
    source.createAgentMetadata.mockReturnValue(metadata);
    render(() => (
      <RoutineHistory
        {...source}
        isPending={false}
        splits
        records={[TRIAGE, ASK_ONLY]}
      />
    ));
    expect(row('Loading run')).toBeTruthy();
    expect(row('Weekly digest')).toBeTruthy();
    // A conversation that's gone leaves the run, without a way to open it.
    setMetadata({ status: 'unavailable' });
    fireEvent.click(rowButton('Untitled run'), { shiftKey: true });
    expect(source.onOpen).not.toHaveBeenCalled();
    expect(
      details().queryByRole('button', { name: /Open conversation/ })
    ).toBeNull();
  });

  it('holds a suspending conversation name at its row', () => {
    const source = sources();
    source.createAgentMetadata.mockImplementation(() => {
      const [name] = createResource(() => new Promise<string>(() => {}));
      return () => ({
        status: 'ready',
        entity: entity({ type: 'agent', id: 'session-triage' }, name() ?? ''),
      });
    });
    render(() => (
      <Suspense fallback={<div>Outer loading</div>}>
        <div>Editor</div>
        <RoutineHistory
          {...source}
          isPending={false}
          records={[TRIAGE, ASK_ONLY]}
        />
      </Suspense>
    ));
    expect(screen.queryByText('Outer loading')).toBeNull();
    expect(screen.getByText('Editor')).toBeTruthy();
    expect(row('Loading run')).toBeTruthy();
    expect(row('Weekly digest')).toBeTruthy();
  });
});

describe('run details', () => {
  it('shows the newest run that acted, then the one chosen', () => {
    renderHistory([...SKIPS, TRIAGE, FAILED]);
    expect(rowButton('Invoice is overdue').getAttribute('aria-current')).toBe(
      'true'
    );
    expect(
      details().getByRole('heading', { name: 'Invoice is overdue' })
    ).toBeTruthy();
    fireEvent.click(rowButton('Triage the thread'));
    expect(rowButton('Triage the thread').getAttribute('aria-current')).toBe(
      'true'
    );
    expect(
      details().getByRole('heading', { name: 'Triage the thread' })
    ).toBeTruthy();
    // Back returns a narrow pane to the list and the newest run.
    fireEvent.click(screen.getByRole('button', { name: 'Runs' }));
    expect(rowButton('Invoice is overdue').getAttribute('aria-current')).toBe(
      'true'
    );
  });

  it('folds many reads under a few writes', () => {
    renderHistory([TRIAGE]);
    const run = details();
    expect(run.getByText('Acted')).toBeTruthy();
    expect(run.getByText(/took 38 s/)).toBeTruthy();
    expect(
      run.getAllByRole('listitem').map((item) => item.textContent)
    ).toEqual(expect.arrayContaining(['Add label', 'Create draft']));

    const calls = run.getByRole('button', {
      name: '30 calls · 2 writes, 28 reads',
    });
    expect(calls.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(calls);
    expect(run.getByText('Changes · 2')).toBeTruthy();
    expect(run.getByText('Get Message ×20 · List Threads ×8')).toBeTruthy();
    expect(
      run.queryByRole('button', { name: 'Inspect Get Message' })
    ).toBeNull();

    fireEvent.click(run.getByRole('button', { name: 'Show 28 reads' }));
    expect(
      run.getAllByRole('button', { name: 'Inspect Get Message' })
    ).toHaveLength(20);

    fireEvent.click(run.getByRole('button', { name: 'Inspect Add Label' }));
    expect(run.getByText('email.addLabel', { selector: 'dd' })).toBeTruthy();

    // In order lists every call by when it started.
    fireEvent.click(run.getByText('In order'));
    expect(run.queryByText('Changes · 2')).toBeNull();
    expect(
      run.getAllByRole('button', { name: /^(Inspect|Hide) / })
    ).toHaveLength(30);
  });

  it('opens a failed run at the call that failed it', () => {
    renderHistory([FAILED]);
    const run = details();
    expect(run.getByText('Failed at step 1')).toBeTruthy();
    expect(run.getByRole('alert').textContent).toContain(
      'It stopped at step 1, Triage the thread. Call 2 of 2, Update Deal: wasn’t allowed.'
    );
    // The steps it never reached are listed too.
    expect(run.getByText('Reply or plan a follow-up')).toBeTruthy();
    expect(run.getByText('Ask AI · didn’t run')).toBeTruthy();
    // The calls open on the call, already inspected.
    expect(run.getByText('Didn’t go through · 1')).toBeTruthy();
    expect(
      run
        .getByRole('button', { name: 'Hide Update Deal' })
        .getAttribute('aria-expanded')
    ).toBe('true');
    expect(run.getByText('crm.updateDeal', { selector: 'dd' })).toBeTruthy();
  });

  it('shows why a call failed, every call the step made, and how long each step took', () => {
    renderHistory([
      toHistoryRecord({
        id: 'run-conflict',
        result: {
          version: 1,
          configuration_revision: 3,
          resource: null,
          error: 'Error: the label couldn’t be added',
          steps: [
            {
              path: '0',
              kind: 'code',
              duration_ms: 4100,
              calls: [
                {
                  operation: 'email.getMessage',
                  label: 'Get Message',
                  status: 'completed',
                  started_ms: 0,
                  duration_ms: 20,
                },
                {
                  operation: 'email.addLabel',
                  label: 'Add Label',
                  write: true,
                  status: 'failed',
                  started_ms: 30,
                  duration_ms: 90,
                  error: {
                    status: 409,
                    code: 'conflict',
                    message: 'Label exists',
                  },
                },
              ],
              calls_truncated: true,
              tally: { reads: 140, writes: 1, failed: 1 },
              error: 'Error: the label couldn’t be added',
            },
          ],
        },
        start_time: today(9, 0),
        end_time: today(9, 0, 5),
        is_success: false,
      }),
    ]);
    const run = details();
    expect(run.getByRole('alert').textContent).toContain(
      'conflict: Label exists'
    );
    expect(run.getByText('Code · 4.1 s · failed')).toBeTruthy();
    expect(run.getByText(/^141 calls · 1 write, 140 reads/)).toBeTruthy();
    expect(run.getByText('Showing the first 2 of 141 calls.')).toBeTruthy();
    // The failed call opens inspected, with its response and error.
    expect(run.getByText('HTTP 409', { selector: 'dd' })).toBeTruthy();
    expect(
      run.getByText('conflict: Label exists', { selector: 'dd' })
    ).toBeTruthy();
  });

  it('explains a skipped run', () => {
    renderHistory([SKIPS[0] as HistoryRecord]);
    expect(
      details().getByText(
        'The trigger’s condition wasn’t met (12% likely yes), so no step ran. Nothing was changed.'
      )
    ).toBeTruthy();
    expect(details().queryByText(/took/)).toBeNull();
  });

  it('names a skipped run by the item its condition read', () => {
    renderHistory(
      [
        {
          ...(SKIPS[0] as HistoryRecord),
          run: {
            at: today(7, 50),
            start: {
              kind: 'event',
              event: 'email.message_received',
              item: { kind: 'email', title: 'Lunch on Friday?' },
            },
          },
        },
      ],
      { describeTrigger: () => 'New email received' }
    );
    expect(rowNames()).toEqual(['Lunch on Friday?']);
    expect(
      details().getByRole('heading', { name: 'Lunch on Friday?' })
    ).toBeTruthy();
  });

  it('opens a run that only asked AI in the same pane, with its conversation a click away', () => {
    const source = renderHistory([TRIAGE, ASK_ONLY]);
    fireEvent.click(rowButton('Weekly digest'));
    expect(source.onOpen).not.toHaveBeenCalled();
    const run = details();
    expect(run.getByRole('heading', { name: 'Weekly digest' })).toBeTruthy();
    expect(run.getByText('Ask AI')).toBeTruthy();
    fireEvent.click(run.getByRole('button', { name: /Open conversation/ }));
    fireEvent.click(run.getByRole('button', { name: 'Open in new split' }));
    expect(source.onOpen.mock.calls).toEqual([
      [{ type: 'chat', id: 'chat-ask' }, false],
      [{ type: 'chat', id: 'chat-ask' }, true],
    ]);
  });

  it('opens a conversation in a new split with Shift, where there are splits', () => {
    const source = renderHistory([TRIAGE, ASK_ONLY]);
    fireEvent.click(rowButton('Weekly digest'), { shiftKey: true });
    fireEvent.keyDown(rowButton('Invoice is overdue'), {
      key: 'Enter',
      shiftKey: true,
    });
    expect(source.onOpen.mock.calls).toEqual([
      [{ type: 'chat', id: 'chat-ask' }, true],
      [{ type: 'agent', id: 'session-triage' }, true],
    ]);
    cleanup();

    // Phones have no splits: Shift chooses the run.
    const phone = renderHistory([TRIAGE, ASK_ONLY], { splits: false });
    fireEvent.click(rowButton('Weekly digest'), { shiftKey: true });
    expect(phone.onOpen).not.toHaveBeenCalled();
    expect(
      details().getByRole('heading', { name: 'Weekly digest' })
    ).toBeTruthy();
    expect(
      details().queryByRole('button', { name: 'Open in new split' })
    ).toBeNull();
  });

  it('says what started a run and opens the item it was about', () => {
    const onOpenItem = vi.fn();
    const run = toHistoryRecord({
      id: 'run-event',
      result: {
        version: 1,
        resource: null,
        steps: [{ path: '0', kind: 'code', output: { important: 3 } }],
        run: {
          at: today(9, 0),
          started_by: {
            kind: 'event',
            event: 'email.message_received',
            entity_id: 'thread-1',
          },
        },
      },
      start_time: today(9, 0),
      is_success: true,
    });
    renderHistory([run], {
      describeStart: () => 'New email received · first run',
      onOpenItem,
    });
    expect(details().getByText('New email received · first run')).toBeTruthy();
    fireEvent.click(details().getByRole('button', { name: /Open item/ }));
    expect(onOpenItem).toHaveBeenCalledWith(
      { block: 'email', id: 'thread-1' },
      false
    );
    // Output shows by field, and as JSON on request.
    const output = within(details().getByRole('region', { name: 'Returned' }));
    expect(output.getByText('3')).toBeTruthy();
    const raw = output.getByRole('button', { name: 'Show JSON' });
    fireEvent.click(raw);
    expect(output.getByText(/"important": 3/)).toBeTruthy();
  });

  it('names a run by its item, and shows what its Ask AI step replied and changed', () => {
    const itemRun = (id: string, minute: number, agent: object) =>
      toHistoryRecord({
        id,
        result: {
          version: 1,
          resource: { type: 'agent', id: `session-${id}` },
          steps: [{ path: '0', kind: 'agent', duration_ms: 36000, ...agent }],
          run: {
            at: today(9, minute),
            started_by: {
              kind: 'event',
              event: 'email.message_received',
              entity_id: `thread-${id}`,
              item: {
                kind: 'email',
                title: `Invoice ${id} is overdue`,
                from: 'Example Supplier',
              },
            },
          },
        },
        start_time: today(9, minute),
        end_time: today(9, minute, 40),
        is_success: true,
      });
    const source = renderHistory([
      itemRun('a', 14, {
        reply: 'Drafted a reply confirming the payment date.',
        tool_calls: 9,
        changes: 2,
      }),
      itemRun('b', 10, {
        reply: 'Nothing to do here.',
        tool_calls: 3,
        changes: 0,
      }),
    ]);
    // Rows are named by their item, without looking their conversations up.
    expect(rowNames()).toEqual([
      'Invoice a is overdue',
      'Invoice b is overdue',
    ]);
    expect(source.createAgentMetadata).toHaveBeenCalledTimes(1);
    // An Ask AI step known to have changed nothing changed nothing.
    expect(
      within(row('Invoice b is overdue')).getByText('Changed nothing', {
        selector: ':not(.sr-only)',
      })
    ).toBeTruthy();
    expect(
      within(row('Invoice a is overdue')).getByText('Asked AI')
    ).toBeTruthy();

    const run = details();
    expect(
      run.getByRole('heading', { name: 'Invoice a is overdue' })
    ).toBeTruthy();
    expect(run.getByText('36 s')).toBeTruthy();
    expect(
      run.getByText('Drafted a reply confirming the payment date.').className
    ).toContain('line-clamp-3');
    expect(run.getByText('9 tool calls · 2 changes')).toBeTruthy();
    fireEvent.click(run.getByRole('button', { name: /Open conversation/ }));
    expect(source.onOpen).toHaveBeenCalledWith(
      { type: 'agent', id: 'session-a' },
      false
    );
    // Shift on a row opens its conversation, unchecked.
    fireEvent.click(rowButton('Invoice b is overdue'), { shiftKey: true });
    expect(source.onOpen).toHaveBeenLastCalledWith(
      { type: 'agent', id: 'session-b' },
      true
    );
  });

  it('opens a routine the run created', () => {
    const onOpenRoutine = vi.fn();
    renderHistory([TRIAGE], { onOpenRoutine });
    fireEvent.click(
      details().getByRole('button', { name: /Follow up on the invoice/ })
    );
    expect(onOpenRoutine).toHaveBeenCalledWith('routine-follow-up');
  });

  it('says whom a run’s code acted as, only when it ran code', () => {
    const acting = (steps: object[], codeActsAs?: string) =>
      toHistoryRecord({
        id: `run-${codeActsAs}-${steps.length}`,
        result: {
          version: 1,
          resource: null,
          steps,
          run: {
            at: today(9, 0),
            started_by: { kind: 'manual', by: 'macro|owner@example.com' },
            ...(codeActsAs ? { code_acts_as: codeActsAs } : {}),
          },
        },
        start_time: today(9, 0),
        is_success: true,
      });
    const header = (record: HistoryRecord) => {
      cleanup();
      renderHistory([record]);
      return screen.getByRole('region', { name: 'Run details' }).textContent;
    };
    const code = { path: '0', kind: 'code' };
    expect(header(acting([code], 'owner'))).toContain('Code acted as you');
    expect(header(acting([code], 'agent'))).toContain(
      'Code acted as the agent'
    );
    expect(header(acting([code]))).not.toContain('Code acted as');
    expect(
      header(acting([{ path: '0', kind: 'agent' }], 'owner'))
    ).not.toContain('Code acted as');
  });

  it('reads a run its owner stopped as stopped, not failed', () => {
    renderHistory([
      toHistoryRecord({
        id: 'run-stopped',
        result: { version: 1, resource: null, stopped: true },
        start_time: today(9, 0),
        end_time: today(9, 0, 1),
        is_success: false,
      }),
    ]);
    expect(
      within(row('Untitled run')).getByText('Stopped before it finished')
    ).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(
      details().getByText('It was stopped before it finished.')
    ).toBeTruthy();
  });

  it('shows why a run failed before any step', () => {
    const reason = 'The item that triggered this routine couldn’t be read.';
    renderHistory([
      toHistoryRecord({
        id: 'run-early',
        result: { version: 1, resource: null, error: reason },
        start_time: today(9, 0),
        end_time: today(9, 0, 1),
        is_success: false,
      }),
    ]);
    const alert = details().getByRole('alert').textContent;
    expect(alert).toContain(reason);
    expect(alert).toContain('It failed before any step ran.');
  });
});

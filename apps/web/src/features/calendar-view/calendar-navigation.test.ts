import { onPerfMark } from '@app/observability/perf-marks';
import { paneRoute } from '@app/routes/app-route';
import type {
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { calendarKeys } from '@queries/calendar/keys';
import { QueryClient } from '@tanstack/solid-query';
import { createRoot, onCleanup } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultEditorInitialValues } from '../calendar/components/composer/event-form-model';
import { calendarViewContent, openCalendarView } from './calendar-navigation';
import { createCalendarOpening } from './calendar-opening';

describe('Calendar view navigation', () => {
  it('builds route-backed component content', () => {
    expect(
      calendarViewContent({
        period: 'dayGridMonth',
        eventId: 'event-1',
        occurrenceKey: 'instance-1',
      })
    ).toMatchObject({
      type: 'component',
      id: 'calendar',
      params: {
        eventId: 'event-1',
        occurrenceKey: 'instance-1',
        focusRequestId: expect.any(Number),
      },
      entryMetadata: {
        route: paneRoute({
          id: 'view-calendar',
          params: { period: 'dayGridMonth' },
        }),
        search: {
          calendar: { eventId: ['event-1'], occurrenceKey: ['instance-1'] },
        },
      },
    });
  });

  it('keeps a recovery draft in local navigation state, never the URL', () => {
    const recovery = {
      id: 'draft-1',
      initialValues: {
        ...defaultEditorInitialValues(new Date('2030-01-01T10:00:00')),
        title: 'Private draft',
      },
      initialMetadata: { timeZone: 'UTC' },
      error: 'Write refused',
    };
    const content = calendarViewContent({ period: 'timeGridWeek', recovery });
    expect(content.type).toBe('component');
    if (content.type !== 'component') throw new Error('Expected component');
    expect(content.params?.recovery).toEqual(recovery);
    expect(content.entryMetadata).not.toHaveProperty('search');
  });
  it('retargets an existing Calendar component without a block handle', () => {
    const replace = vi.fn();
    const activate = vi.fn();
    const existing = { replace, activate } as unknown as SplitHandle;
    const manager = {
      getSplitByContent: vi.fn(() => existing),
      openWithSplit: vi.fn(),
    } as unknown as SplitManager;

    openCalendarView(
      { period: 'timeGridDay', eventId: 'event-2' },
      { manager }
    );

    expect(manager.getSplitByContent).toHaveBeenCalledWith(
      'component',
      'calendar'
    );
    expect(replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        type: 'component',
        id: 'calendar',
        entryMetadata: expect.objectContaining({
          search: { calendar: { eventId: ['event-2'] } },
        }),
      }),
      mergeHistory: true,
      referredFrom: undefined,
    });
    expect(activate).toHaveBeenCalledOnce();
    expect(manager.openWithSplit).not.toHaveBeenCalled();
  });

  it('retargets an existing Calendar without taking focus when asked not to', () => {
    const replace = vi.fn();
    const activate = vi.fn();
    const manager = {
      getSplitByContent: vi.fn(() => ({ replace, activate })),
      openWithSplit: vi.fn(),
    } as unknown as SplitManager;

    openCalendarView({ eventId: 'event-4' }, { manager, activate: false });

    expect(replace).toHaveBeenCalledOnce();
    expect(activate).not.toHaveBeenCalled();
  });

  it('opens the Calendar route when no instance exists', () => {
    const manager = {
      getSplitByContent: vi.fn(),
      openWithSplit: vi.fn(),
    } as unknown as SplitManager;

    openCalendarView(
      { period: 'timeGridWeek', eventId: 'event-3' },
      { manager, openInNewSplit: true, referredFrom: 'sidebar' }
    );

    expect(manager.openWithSplit).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'component', id: 'calendar' }),
      {
        activate: true,
        referredFrom: 'sidebar',
        preferNewSplit: true,
        handle: undefined,
        mergeHistory: undefined,
      }
    );
  });

  it('says whether the Calendar opened', () => {
    const opened = {
      getSplitByContent: vi.fn(),
      openWithSplit: vi.fn(() => ({ status: 'navigating' })),
    } as unknown as SplitManager;
    const unavailable = {
      getSplitByContent: vi.fn(),
      openWithSplit: vi.fn(() => ({ status: 'unavailable' })),
    } as unknown as SplitManager;

    expect(openCalendarView({}, { manager: opened })).toBe(true);
    expect(openCalendarView({}, { manager: unavailable })).toBe(false);
  });
});

describe('Opening Calendar', () => {
  function openCalendar(native: boolean) {
    return createRoot((dispose) => {
      const client = new QueryClient();
      const marks: string[] = [];
      onCleanup(onPerfMark((name) => marks.push(name)));
      const stage = createCalendarOpening(native ? client : undefined);
      const read = (queryKey: readonly unknown[]) =>
        client.fetchQuery({ queryKey, queryFn: async () => [] });
      return { stage, marks, read, dispose };
    });
  }

  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('requestAnimationFrame', (fn: FrameRequestCallback) =>
      setTimeout(fn, 16)
    );
    vi.stubGlobal('cancelAnimationFrame', clearTimeout);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('gives touch a paint before each build without marking browser opens', () => {
    const { stage, marks, dispose } = openCalendar(false);
    try {
      expect(stage()).toBe('placeholder');
      vi.advanceTimersByTime(16);
      expect(stage()).toBe('placeholder');
      for (const name of ['shell', 'page', 'grid']) {
        vi.advanceTimersByTime(17);
        expect(stage()).toBe(name);
      }
      expect(marks).toEqual([]);
    } finally {
      dispose();
    }
  });

  it('records only the first occurrences fetch during a native open', async () => {
    const { read, marks, dispose } = openCalendar(true);
    try {
      vi.advanceTimersByTime(34);
      await read(['other']);
      await read(calendarKeys.occurrences('one', undefined).queryKey);
      await read(calendarKeys.occurrences('two', undefined).queryKey);
      vi.advanceTimersByTime(17);
      expect(marks).toEqual([
        'calendar.view-loaded',
        'calendar.skeleton-painted',
        'calendar.pages-staged',
        'calendar.occurrences-started',
        'calendar.occurrences-answered',
        'calendar.mounted',
      ]);
    } finally {
      dispose();
    }
  });

  it('ignores later preloads when opening on fresh data', async () => {
    const { read, marks, dispose } = openCalendar(true);
    try {
      vi.advanceTimersByTime(60);
      await read(calendarKeys.occurrences('one', undefined).queryKey);
      expect(marks.at(-1)).toBe('calendar.mounted');
    } finally {
      dispose();
    }
  });

  it('cancels the pending build on navigation', () => {
    const { stage, dispose } = openCalendar(true);
    vi.advanceTimersByTime(16);
    dispose();
    vi.advanceTimersByTime(100);
    expect(stage()).toBe('placeholder');
  });
});

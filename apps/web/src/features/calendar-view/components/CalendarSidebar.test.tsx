/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import type { CalendarOccurrenceDataOptions } from '@app/features/calendar/hooks/use-calendar-occurrence-data';
import {
  type CalendarEvent,
  TEAM_OOO_SOURCE_ID,
} from '@app/features/calendar/types';
import type { TeamOutOfOfficeItem } from '@service-storage/generated/schemas/teamOutOfOfficeItem';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  useQueries,
  useQueryClient,
} from '@tanstack/solid-query';
import userEvent from '@testing-library/user-event';
import { addDays, format } from 'date-fns';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CalendarFocusOccurrence } from '../calendar-focus-target';
import {
  CalendarMiniCalendar,
  CalendarSourcesSection,
  TeamOooUpcomingList,
} from './CalendarSidebar';

const requests = vi.hoisted(() => ({
  teamOoo: vi.fn<() => Promise<TeamOutOfOfficeItem[]>>(),
  occurrences: vi.fn<(options: CalendarOccurrenceDataOptions) => void>(),
  userId: 'viewer',
}));

vi.mock('@core/context/user', () => ({
  useUserId: () => () => requests.userId,
}));
vi.mock('@core/user', () => ({
  getDisplayName: (id: string) =>
    id === 'macro|jackson@macro.com'
      ? 'Jackson Kustec'
      : `Teammate ${id.slice('macro|teammate-'.length, id.indexOf('@'))}`,
  tryMacroId: (id: string) => id,
}));
vi.mock('@core/component/UserIcon', () => ({
  UserIcon: () => <span />,
}));
vi.mock('@app/features/scheduling/calendar-actions', () => ({
  CalendarSchedulingActions: () => null,
}));
vi.mock('@queries/calendar/team-ooo', () => ({
  useTeamOutOfOfficeQueries: (input: () => { ranges: { start: string }[] }) =>
    useQueries(() => ({
      queries: input().ranges.map((range) => ({
        queryKey: ['team-ooo', range.start],
        queryFn: requests.teamOoo,
      })),
    })),
}));
vi.mock('@app/features/calendar/hooks/use-calendar-occurrence-data', () => ({
  useCalendarOccurrenceData: (options: CalendarOccurrenceDataOptions) => {
    requests.occurrences(options);
    return { visibleEvents: () => [] };
  },
}));
vi.mock('@app/features/calendar/hooks/use-calendar-color', () => ({
  useSetCalendarColor: () => vi.fn(),
}));
vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarTeamOooFlag: () => () => true,
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    data: {
      members: [
        { user_id: 'viewer' },
        { user_id: 'macro|teammate-1@example.com' },
        { user_id: 'macro|teammate-2@example.com' },
      ],
    },
  }),
}));

const [selectedEvent, setSelectedEvent] = createSignal<CalendarEvent>();
const [selectedEventAnchor, setSelectedEventAnchor] =
  createSignal<HTMLElement>();
const [overlayVisible, setOverlayVisible] = createSignal(false);
const [hiddenSources, setHiddenSources] = createSignal(new Set<string>());
const setSourcesVisibility = vi.fn((ids: string[], visible: boolean) => {
  if (ids.includes(TEAM_OOO_SOURCE_ID)) setOverlayVisible(visible);
  setHiddenSources((current) => {
    const next = new Set(current);
    for (const id of ids) {
      if (visible) next.delete(id);
      else next.add(id);
    }
    return next;
  });
});
const selectEvent = vi.fn(
  (event: CalendarEvent, anchor: HTMLElement, _origin?: 'grid' | 'agenda') => {
    setSelectedEvent(event);
    setSelectedEventAnchor(anchor);
  }
);
const gotoDate = vi.fn<(date: Date) => void>();
const focusOccurrence =
  vi.fn<(occurrence: CalendarFocusOccurrence, onTimeout: () => void) => void>();
const closeEventDetails = vi.fn(() => {
  setSelectedEvent(undefined);
  setSelectedEventAnchor(undefined);
});

vi.mock('@app/features/calendar/components/CalendarViewContext', () => ({
  useCalendarView: () => ({
    displaySettings: { weekStartsOn: 1 },
    sourceById: () => new Map(),
    sources: () => [
      {
        id: 'work',
        name: 'Work',
        color: '#517be6',
        emailAddress: 'owner@example.com',
        emailLinkId: 'account',
        isPrimary: true,
      },
    ],
    setSourceVisibility: (id: string, visible: boolean) =>
      setSourcesVisibility([id], visible),
    setSourcesVisibility,
    sourcesReady: () => true,
    selectedEvent,
    selectedEventAnchor,
    selectEvent,
    closeEventDetails,
    isSourceVisible: (sourceId: string) =>
      sourceId === TEAM_OOO_SOURCE_ID
        ? overlayVisible()
        : !hiddenSources().has(sourceId),
  }),
}));
vi.mock('@app/features/calendar/context/calendar-navigation-context', () => ({
  useCalendarNavigation: () => ({
    activeDate: () => undefined,
    periodView: () => 'timeGridDay',
    weekRange: () => undefined,
    gotoDate,
  }),
}));
vi.mock('../calendar-focus-target', () => ({
  useCalendarFocus: () => ({ focusOccurrence }),
}));
vi.mock('@app/components/view-shell', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  useViewShell: () => ({ aside: { isOverlay: () => false } }),
}));

/** One all-day absence per person, on consecutive days four weeks out. */
function teamOooItems(count = 1): TeamOutOfOfficeItem[] {
  return Array.from({ length: count }, (_, index) => {
    const day = format(addDays(new Date(), 28 + index), 'yyyy-MM-dd');
    const nextDay = format(addDays(new Date(), 29 + index), 'yyyy-MM-dd');
    return {
      eventId: `ooo-${index + 1}`,
      occurrenceKey: day,
      ownerId:
        index === 0
          ? 'macro|jackson@macro.com'
          : `macro|teammate-${index + 1}@macro.com`,
      time: { kind: 'allDay', startDate: day, endDate: nextDay },
    };
  });
}

function renderList() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  let refetch!: () => Promise<unknown>;
  function Harness() {
    const queryClient = useQueryClient();
    refetch = () => queryClient.refetchQueries({ queryKey: ['team-ooo'] });
    return <TeamOooUpcomingList />;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  return { refetch: () => refetch() };
}

const rows = () =>
  screen.queryAllByRole('button', { name: /^(Jackson Kustec|Teammate \d+)/ });
const toggle = () =>
  screen.queryByRole('button', { name: /more$|^Show less$/ });

const scrollIntoView = vi.fn();
beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  Element.prototype.scrollIntoView = scrollIntoView;
  vi.stubGlobal('scrollTo', vi.fn());
  localStorage.removeItem('calendar-sidebar-groups:viewer');
});

afterEach(() => {
  cleanup();
  setSelectedEvent(undefined);
  setSelectedEventAnchor(undefined);
  setOverlayVisible(false);
  setHiddenSources(new Set<string>());
  vi.useRealTimers();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

describe('calendar source groups', () => {
  it('persists the initially folded team group and controls nested member visibility', async () => {
    requests.teamOoo.mockResolvedValue([
      { ...teamOooItems()[0], ownerId: 'macro|teammate-1@example.com' },
    ]);
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const App = () => (
      <QueryClientProvider client={client}>
        <CalendarSourcesSection />
      </QueryClientProvider>
    );
    const first = render(App);
    expect(
      screen
        .getByRole('checkbox', { name: /Work/ })
        .closest('[data-view-sidebar-branch]')
    ).not.toBeNull();
    fireEvent.click(
      screen.getByRole('button', { name: 'Collapse owner@example.com' })
    );
    expect(setSourcesVisibility).not.toHaveBeenCalled();
    expect(
      screen
        .getByRole('button', { name: 'Expand Team out of office' })
        .getAttribute('aria-expanded')
    ).toBe('false');
    fireEvent.click(
      screen.getByRole('button', { name: 'Expand Team out of office' })
    );
    const absence = await screen.findByRole('button', { name: /^Teammate 1/ });
    fireEvent.click(absence);
    expect(gotoDate).toHaveBeenCalledOnce();
    expect(selectEvent).toHaveBeenCalledWith(
      expect.objectContaining({ eventId: 'ooo-1' }),
      absence,
      'agenda'
    );
    const member = await screen.findByRole('checkbox', { name: 'Teammate 1' });
    expect(member.closest('[data-view-sidebar-branch]')).not.toBeNull();
    fireEvent.click(member);
    expect(setSourcesVisibility).toHaveBeenLastCalledWith(
      [TEAM_OOO_SOURCE_ID, 'team-ooo:macro|teammate-1@example.com'],
      true
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 2' })).toHaveProperty(
      'checked',
      false
    );
    fireEvent.click(
      screen.getByRole('checkbox', { name: 'Team out of office' })
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 1' })).toHaveProperty(
      'checked',
      true
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 2' })).toHaveProperty(
      'checked',
      true
    );
    fireEvent.click(
      screen.getByRole('checkbox', { name: 'Team out of office' })
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 1' })).toHaveProperty(
      'checked',
      false
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 2' })).toHaveProperty(
      'checked',
      false
    );
    first.unmount();
    const second = render(App);
    expect(
      screen
        .getByRole('button', { name: 'Expand owner@example.com' })
        .getAttribute('aria-expanded')
    ).toBe('false');
    expect(
      screen
        .getByRole('button', { name: 'Collapse Team out of office' })
        .getAttribute('aria-expanded')
    ).toBe('true');
    fireEvent.click(
      screen.getByRole('button', { name: 'Collapse Team out of office' })
    );
    second.unmount();
    render(App);
    expect(
      screen
        .getByRole('button', { name: 'Expand Team out of office' })
        .getAttribute('aria-expanded')
    ).toBe('false');
    client.clear();
  });
});
describe('CalendarMiniCalendar', () => {
  it('browses the mini month without reading occurrences or navigating the main grid', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 10, 13));
    const user = userEvent.setup();
    render(() => <CalendarMiniCalendar />);
    expect(requests.occurrences).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Go to next month' }));
    expect(requests.occurrences).not.toHaveBeenCalled();
    expect(gotoDate).not.toHaveBeenCalled();
  });
  it('changes only the mini when its month picker or Go to date submits', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 10, 13));
    const user = userEvent.setup();
    render(() => <CalendarMiniCalendar />);
    await user.click(screen.getByRole('button', { name: 'Choose month' }));
    await user.click(screen.getByRole('button', { name: 'March 2026' }));
    expect(
      screen.getByRole('button', { name: 'Choose month' }).textContent
    ).toContain('March 2026');
    expect(gotoDate).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Choose month' }));
    const dateInput = screen.getByLabelText('Go to date');
    fireEvent.input(dateInput, { target: { value: '2031-06-11' } });
    fireEvent.keyDown(dateInput, { key: 'Enter' });
    expect(
      screen.getByRole('button', { name: 'Choose month' }).textContent
    ).toContain('June 2031');
    expect(gotoDate).not.toHaveBeenCalled();
    expect(screen.queryByLabelText('Go to date')).toBeNull();
  });
  it.each([
    {
      date: new Date(2026, 9, 31),
      direction: 'next',
      target: new Date(2026, 10, 30),
    },
    {
      date: new Date(2027, 0, 31),
      direction: 'next',
      target: new Date(2027, 1, 28),
    },
    {
      date: new Date(2028, 0, 31),
      direction: 'next',
      target: new Date(2028, 1, 29),
    },
    {
      date: new Date(2027, 2, 31),
      direction: 'previous',
      target: new Date(2027, 1, 28),
    },
  ])(
    'keeps keyboard navigation usable after browsing $direction from $date',
    async ({ date, direction, target }) => {
      vi.useFakeTimers({ toFake: ['Date'] });
      vi.setSystemTime(date);
      const user = userEvent.setup();
      render(() => <CalendarMiniCalendar />);

      await user.click(
        screen.getByRole('gridcell', {
          name: '31',
          selected: true,
        })
      );
      await user.click(
        screen.getByRole('button', { name: `Go to ${direction} month` })
      );
      expect(gotoDate).toHaveBeenCalledTimes(1);
      if (direction === 'previous') await user.tab();
      await user.tab();

      expect(document.activeElement).toBe(
        screen.getByRole('gridcell', {
          name: String(target.getDate()),
          selected: false,
        })
      );
      await user.keyboard('{ArrowLeft}{Enter}');
      expect(gotoDate).toHaveBeenLastCalledWith(addDays(target, -1));
    }
  );
  it('keeps keyboard month changes independent until a day is selected', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2027, 0, 31));
    const user = userEvent.setup();
    render(() => <CalendarMiniCalendar />);

    await user.click(
      screen.getByRole('gridcell', { name: '31', selected: true })
    );
    await user.keyboard('{PageDown}{ArrowRight}');

    expect(gotoDate).toHaveBeenCalledTimes(1);
    expect(
      screen.getByRole('button', { name: 'Choose month' }).textContent
    ).toContain('March 2027');
    expect(document.activeElement).toBe(
      screen.getByRole('gridcell', { name: '1', selected: false })
    );
    await user.keyboard('{Enter}');
    expect(gotoDate).toHaveBeenLastCalledWith(new Date(2027, 2, 1));
  });
});

describe('TeamOooUpcomingList', () => {
  it('keeps the selected row attached when the poll refetches', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    const { refetch } = renderList();

    fireEvent.click(await screen.findByRole('button', { name: /Jackson/ }));
    const anchor = selectEvent.mock.calls[0][1];
    expect(anchor.getAttribute('aria-current')).toBe('true');
    const initialRequests = requests.teamOoo.mock.calls.length;

    await refetch();

    expect(requests.teamOoo).toHaveBeenCalledTimes(initialRequests * 2);
    expect(screen.getByRole('button', { name: /Jackson/ })).toBe(anchor);
    expect(anchor.isConnected).toBe(true);

    requests.teamOoo.mockRejectedValue(new Error('Refresh unavailable'));
    await refetch();
    expect(anchor.isConnected).toBe(true);
    expect(anchor.getAttribute('aria-current')).toBe('true');
    expect(screen.getByRole('alert')).toBeTruthy();
  });

  it('shows ten rows and the rest behind a "+N more" toggle', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    renderList();

    await screen.findByRole('button', { name: /Jackson/ });

    expect(rows()).toHaveLength(10);
    expect(toggle()?.textContent).toBe('+5 more');
    expect(toggle()?.getAttribute('aria-expanded')).toBe('false');
  });

  it('expands to every row and collapses again', async () => {
    const user = userEvent.setup();
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    renderList();
    await screen.findByRole('button', { name: /Jackson/ });
    const control = toggle();
    if (!control) throw new Error('missing "+N more" toggle');

    await user.click(control);

    expect(rows()).toHaveLength(15);
    expect(toggle()).toBe(control);
    expect(control.textContent).toBe('Show less');
    expect(control.getAttribute('aria-expanded')).toBe('true');
    expect(scrollIntoView.mock.contexts.at(-1)).toBe(control);

    await user.click(control);

    expect(rows()).toHaveLength(10);
    expect(control.textContent).toBe('+5 more');
    expect(control.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(control);
  });

  it('opens a row past the tenth from the expanded list', async () => {
    const user = userEvent.setup();
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    renderList();
    await screen.findByRole('button', { name: /Jackson/ });

    await user.click(screen.getByRole('button', { name: '+5 more' }));
    const row = screen.getByRole('button', { name: /^Teammate 14/ });
    await user.click(row);

    expect(selectEvent).toHaveBeenCalledTimes(1);
    expect(selectEvent.mock.calls[0][1]).toBe(row);
    expect(row.getAttribute('aria-current')).toBe('true');
  });

  it('closes the details when Show less removes their row', async () => {
    const user = userEvent.setup();
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    renderList();
    await screen.findByRole('button', { name: /Jackson/ });
    await user.click(screen.getByRole('button', { name: '+5 more' }));
    fireEvent.click(screen.getByRole('button', { name: /^Teammate 14/ }));

    screen.getByRole('button', { name: 'Show less' }).focus();
    await user.keyboard('{Enter}');

    expect(rows()).toHaveLength(10);
    expect(closeEventDetails).toHaveBeenCalledTimes(1);
  });

  it('keeps the details open when Show less keeps their row', async () => {
    const user = userEvent.setup();
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    renderList();
    await user.click(await screen.findByRole('button', { name: '+5 more' }));
    fireEvent.click(screen.getByRole('button', { name: /^Teammate 3/ }));

    screen.getByRole('button', { name: 'Show less' }).focus();
    await user.keyboard('{Enter}');

    expect(rows()).toHaveLength(10);
    expect(closeEventDetails).not.toHaveBeenCalled();
  });

  it('stays expanded when the poll refetches', async () => {
    const user = userEvent.setup();
    requests.teamOoo.mockImplementation(async () => teamOooItems(15));
    const { refetch } = renderList();
    await screen.findByRole('button', { name: /Jackson/ });
    await user.click(screen.getByRole('button', { name: '+5 more' }));

    await refetch();

    expect(rows()).toHaveLength(15);
    expect(toggle()?.textContent).toBe('Show less');
  });

  it('follows count changes and keeps the expanded choice', async () => {
    const user = userEvent.setup();
    let count = 15;
    requests.teamOoo.mockImplementation(async () => teamOooItems(count));
    const { refetch } = renderList();
    await screen.findByRole('button', { name: /Jackson/ });
    await user.click(screen.getByRole('button', { name: '+5 more' }));

    count = 10;
    await refetch();

    expect(rows()).toHaveLength(10);
    expect(toggle()).toBeNull();

    count = 12;
    await refetch();

    expect(rows()).toHaveLength(12);
    expect(toggle()?.textContent).toBe('Show less');

    await user.click(screen.getByRole('button', { name: 'Show less' }));
    count = 13;
    await refetch();

    expect(rows()).toHaveLength(10);
    expect(toggle()?.textContent).toBe('+3 more');
  });

  it('opens on the grid chip when the overlay shows the absence', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    setOverlayVisible(true);
    renderList();

    fireEvent.click(await screen.findByRole('button', { name: /Jackson/ }));

    const [item] = teamOooItems();
    expect(focusOccurrence).toHaveBeenCalledTimes(1);
    expect(focusOccurrence.mock.calls[0][0]).toMatchObject({
      eventId: item.eventId,
      occurrenceKey: item.occurrenceKey,
    });
    expect(gotoDate).toHaveBeenCalledWith(
      focusOccurrence.mock.calls[0][0].date
    );
    expect(selectEvent).not.toHaveBeenCalled();
  });

  it('falls back to the row when the chip never renders', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    setOverlayVisible(true);
    renderList();
    const row = await screen.findByRole('button', { name: /Jackson/ });
    fireEvent.click(row);

    const [, onTimeout] = focusOccurrence.mock.calls[0];
    onTimeout();

    expect(selectEvent).toHaveBeenCalledTimes(1);
    expect(selectEvent.mock.calls[0][1]).toBe(row);
    expect(selectEvent.mock.calls[0][2]).toBe('agenda');
    expect(row.getAttribute('aria-current')).toBe('true');
  });

  it('opens on the row when the overlay is hidden', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    renderList();
    const row = await screen.findByRole('button', { name: /Jackson/ });

    fireEvent.click(row);

    expect(focusOccurrence).not.toHaveBeenCalled();
    expect(gotoDate).toHaveBeenCalledTimes(1);
    expect(selectEvent).toHaveBeenCalledTimes(1);
    expect(selectEvent.mock.calls[0][1]).toBe(row);
    expect(selectEvent.mock.calls[0][2]).toBe('agenda');
  });
});

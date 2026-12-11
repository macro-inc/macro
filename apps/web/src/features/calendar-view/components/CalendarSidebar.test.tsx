/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { ViewSidebar } from '@app/components/view-shell';
import type { CalendarOccurrenceDataOptions } from '@app/features/calendar/hooks/use-calendar-occurrence-data';
import {
  type CalendarEvent,
  TEAM_OOO_SOURCE_ID,
} from '@app/features/calendar/types';
import type { SchedulingCapabilities } from '@app/features/scheduling/context/scheduling-context';
import { SchedulingProvider } from '@app/features/scheduling/context/scheduling-context';
import {
  type EventType,
  newEventType,
  newSchedule,
  type SchedulingProfile,
} from '@app/features/scheduling/core/types';
import type { TeamOutOfOfficeItem } from '@service-storage/generated/schemas/teamOutOfOfficeItem';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  useQueries,
  useQueryClient,
} from '@tanstack/solid-query';
import userEvent from '@testing-library/user-event';
import { addDays, format } from 'date-fns';
import { createSignal, type JSX, type ParentProps } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CalendarFocusOccurrence } from '../calendar-focus-target';
import { CalendarBookingLinksSection } from '../views/booking-links-section';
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

const booking = vi.hoisted(() => ({
  profile: undefined as SchedulingProfile | undefined,
  navigate: vi.fn(async () => {}),
  copy: vi.fn(async () => {}),
  calendarReady: true as boolean | undefined,
}));
const [userRevision, setUserRevision] = createSignal(0);
const [profileRevision, setProfileRevision] = createSignal(0);
const bookingCapabilities: SchedulingCapabilities = {
  userId: () => {
    userRevision();
    return requests.userId;
  },
  scopes: () => [],
  members: () => [],
  bookingAccounts: () => [],
  canTakeBookings: () => booking.calendarReady,
  connectCalendar: () => {},
  copyLink: booking.copy,
  link: (_profile, slug) => `/app/book/owner/${slug}`,
  createBookingLinkWithAgent: async () => {},
  openTeamSettings: () => {},
  manageBooking: async () => {},
  createSource: () => ({
    profile: () => {
      profileRevision();
      return booking.profile;
    },
    bookings: () => [],
    loading: () => false,
    error: () => undefined,
    saving: () => false,
    save: async (value) => {
      booking.profile = value;
    },
    approve: async () => {},
    cancel: async () => {},
    loadInsights: async () => [],
    setAttendance: async () => {},
    reload: () => {},
  }),
};
vi.mock('@app/features/scheduling/scheduling', () => ({
  SchedulingHost: (props: ParentProps) => (
    <SchedulingProvider value={bookingCapabilities}>
      {props.children}
    </SchedulingProvider>
  ),
}));
vi.mock('@app/features/scheduling/views/event-editor-view', () => ({
  EventEditor: (props: {
    event: EventType;
    dialogTitle: string;
    onCancel: () => void;
  }) => (
    <div role="dialog" aria-label={props.dialogTitle}>
      <span>{props.event.title}</span>
      <button onClick={props.onCancel}>Close editor</button>
    </div>
  ),
}));
vi.mock('@app/features/scheduling/views/event-details-view', () => ({
  EventDetailsDialog: (props: {
    event: EventType;
    opener?: HTMLElement;
    onClose: () => void;
    onEdit: (event: EventType, opener?: HTMLElement) => void;
  }) => (
    <div role="dialog" aria-label="Booking link details">
      <span>{props.event.title}</span>
      <button onClick={props.onClose}>Close details</button>
      <button
        onClick={() => {
          props.onClose();
          props.onEdit(props.event, props.opener);
        }}
      >
        Edit details
      </button>
    </div>
  ),
}));
vi.mock('@app/lib/split-router', async (original) => ({
  ...(await original<typeof import('@app/lib/split-router')>()),
  useNavigate: () => booking.navigate,
}));

vi.mock('@core/context/user', () => ({
  useUserId: () => () => {
    userRevision();
    return requests.userId;
  },
  useEmail: () => () => 'viewer@example.com',
}));
vi.mock('@core/user', () => {
  const getDisplayName = (id: string) =>
    id === 'macro|jackson@macro.com'
      ? 'Jackson Kustec'
      : `Teammate ${id.slice('macro|teammate-'.length, id.indexOf('@'))}`;
  return {
    getDisplayName,
    idToDisplayName: getDisplayName,
    tryMacroId: (id: string) => id,
    hasNoAccount: () => false,
    macroIdToEmail: (id: string) => id.slice('macro|'.length),
    idToEmail: (id: string) => id.slice('macro|'.length),
    getShownEmailFor: (id: string) => id.slice('macro|'.length),
    useAugmentUserWithDmActivity:
      () => (user: { id: string; email: string; name?: string }) =>
        user,
  };
});
vi.mock('@core/component/UserIcon', () => ({
  UserIcon: () => <span />,
}));

// Keep the real people picker and ordering; replace only unrelated directory sources.
vi.mock('virtua/solid', async () => {
  const { For } = await import('solid-js');
  return {
    Virtualizer: (props: {
      data: readonly unknown[];
      children: (item: unknown, index: () => number) => JSX.Element;
    }) => <For each={props.data}>{props.children}</For>,
  };
});
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: () => ({
      items: () => [],
      isLoading: () => false,
      isSearching: () => false,
      isLoadingMore: () => false,
      hasMore: () => false,
      error: () => undefined,
      windowKey: () => undefined,
      loadMore: async () => {},
    }),
  }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@app/features/crm/record-adapter', () => ({
  useCrmContactMentionSource: () => ({
    entities: () => [],
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    retry: async () => {},
    loadMore: async () => {},
  }),
}));
vi.mock('@app/features/crm/crm-search', () => ({
  useCrmCompanySearchSource: () => ({
    companies: () => [],
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    retry: async () => {},
    loadMore: async () => {},
  }),
}));
vi.mock('@queries/contacts/use-directory', () => ({
  usePinnedContactUsers: () => () => [],
}));
vi.mock('@queries/soup/search', () => ({
  validateSearchServiceText: () => false,
  useSearchSoupQuery: () => ({
    status: 'pending',
    data: undefined,
    isFetching: false,
  }),
}));
vi.mock('@entity', async (original) => ({
  ...(await original<Record<string, unknown>>()),
  createEmailsInfiniteQuery: () => ({
    data: [],
    isLoading: false,
    isPending: false,
  }),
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
const teamMemberIds = Array.from(
  { length: 7 },
  (_, index) => `macro|teammate-${index + 1}@example.com`
);
const [chosenMembers, setChosenMembers] = createSignal(
  teamMemberIds.slice(0, 5)
);
const setSourcesVisibility = vi.fn((ids: string[], visible: boolean) => {
  const owners = ids
    .filter((id) => id.startsWith('team-ooo:'))
    .map((id) => id.slice('team-ooo:'.length));
  setChosenMembers((current) =>
    visible
      ? [...new Set([...current, ...owners])]
      : current.filter((id) => !owners.includes(id))
  );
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
  (
    event: CalendarEvent,
    anchor: HTMLElement,
    _origin?: 'grid' | 'agenda',
    _options?: { focus?: boolean }
  ) => {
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
    teamOooMembers: () => teamMemberIds.map((user_id) => ({ user_id })),
    teamOooMemberIds: () => new Set(chosenMembers()),
    teamOooDefaultMemberIds: () => new Set(teamMemberIds.slice(0, 5)),
    setTeamOooMembers: (ids: readonly string[]) =>
      setChosenMembers(teamMemberIds.filter((id) => ids.includes(id))),
    resetTeamOooMembers: () => setChosenMembers(teamMemberIds.slice(0, 5)),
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
  useCalendarFocus: () => ({ focusOccurrence, pendingTarget: () => undefined }),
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
    'IntersectionObserver',
    class {
      constructor(
        private callback: (entries: { isIntersecting: boolean }[]) => void
      ) {}
      observe() {
        this.callback([{ isIntersecting: true }]);
      }
      disconnect() {}
      unobserve() {}
    }
  );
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
  setChosenMembers(teamMemberIds.slice(0, 5));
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
    fireEvent.click(absence, { detail: 1 });
    expect(gotoDate).toHaveBeenCalledOnce();
    expect(selectEvent).toHaveBeenCalledWith(
      expect.objectContaining({ eventId: 'ooo-1' }),
      absence,
      'agenda',
      undefined
    );
    const member = await screen.findByRole('checkbox', { name: 'Teammate 1' });
    expect(member.closest('[data-view-sidebar-branch]')).not.toBeNull();
    expect(member).toHaveProperty('checked', true);
    expect(member).toHaveProperty('disabled', true);
    fireEvent.click(
      screen.getByRole('checkbox', { name: 'Team out of office' })
    );
    expect(member).toHaveProperty('disabled', false);
    fireEvent.click(member);
    expect(setSourcesVisibility).toHaveBeenLastCalledWith(
      ['team-ooo:macro|teammate-1@example.com'],
      false
    );
    expect(screen.queryByRole('checkbox', { name: 'Teammate 1' })).toBeNull();
    expect(screen.getAllByRole('checkbox', { name: /Teammate/ })).toHaveLength(
      4
    );
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Configure team calendars' })
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 2' })).toHaveProperty(
      'checked',
      true
    );
    fireEvent.click(
      screen.getByRole('checkbox', { name: 'Team out of office' })
    );
    expect(screen.getByRole('checkbox', { name: 'Teammate 2' })).toHaveProperty(
      'checked',
      true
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
  it('keeps people-picker rows fixed while toggling and sorts selected teammates first on reopening', async () => {
    requests.teamOoo.mockResolvedValue([]);
    setChosenMembers([teamMemberIds[2], teamMemberIds[4]]);
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <CalendarSourcesSection />
      </QueryClientProvider>
    ));
    const user = userEvent.setup();
    await user.click(
      screen.getByRole('button', { name: 'Expand Team out of office' })
    );
    const trigger = screen.getByRole('button', {
      name: 'Configure team calendars',
    });
    await user.click(trigger);
    const names = () =>
      Array.from(
        document.querySelectorAll('[data-entity-index]'),
        (row) => row.textContent?.match(/Teammate \d+/)?.[0]
      );
    const initial = names();
    expect(initial.slice(0, 2)).toEqual(['Teammate 3', 'Teammate 5']);
    const row = (name: string) =>
      Array.from(
        document.querySelectorAll<HTMLElement>('[data-entity-index]')
      ).find((item) => item.textContent?.includes(name))!;
    await user.click(row('Teammate 3'));
    await user.click(row('Teammate 7'));
    expect(names()).toEqual(initial);
    expect(chosenMembers()).toEqual([teamMemberIds[4], teamMemberIds[6]]);
    await user.click(
      screen.getByRole('combobox', { name: 'Search teammates' })
    );
    await user.keyboard('{Escape}');
    await waitFor(() =>
      expect(document.querySelector('[data-entity-index]')).toBeNull()
    );
    await user.click(trigger);
    expect(names().slice(0, 2)).toEqual(['Teammate 5', 'Teammate 7']);
    await user.type(
      screen.getByRole('combobox', { name: 'Search teammates' }),
      '7'
    );
    expect(names()).toEqual(['Teammate 7']);
    expect(screen.getAllByRole('checkbox', { name: /Teammate/ })).toHaveLength(
      2
    );
    client.clear();
  });

  it('omits the upcoming area and its queries with no chosen teammates', async () => {
    setChosenMembers([]);
    requests.teamOoo.mockResolvedValue([]);
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <CalendarSourcesSection />
      </QueryClientProvider>
    ));
    await userEvent
      .setup()
      .click(screen.getByRole('button', { name: 'Expand Team out of office' }));
    expect(
      screen.getByRole('button', { name: 'Configure team calendars' })
    ).toBeTruthy();
    expect(screen.queryByText('Upcoming events')).toBeNull();
    expect(screen.queryByText(/No shared time off/)).toBeNull();
    expect(screen.queryByText('No teammates chosen')).toBeNull();
    expect(requests.teamOoo).not.toHaveBeenCalled();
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

    fireEvent.click(await screen.findByRole('button', { name: /Jackson/ }), {
      detail: 1,
    });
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

    fireEvent.click(await screen.findByRole('button', { name: /Jackson/ }), {
      detail: 1,
    });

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
    fireEvent.click(row, { detail: 1 });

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

    fireEvent.click(row, { detail: 1 });

    expect(focusOccurrence).not.toHaveBeenCalled();
    expect(gotoDate).toHaveBeenCalledTimes(1);
    expect(selectEvent).toHaveBeenCalledTimes(1);
    expect(selectEvent.mock.calls[0][1]).toBe(row);
    expect(selectEvent.mock.calls[0][2]).toBe('agenda');
  });

  it('moves focus into the details a keyboard opens on the row, not a click', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    renderList();
    const row = await screen.findByRole('button', { name: /Jackson/ });

    fireEvent.click(row, { detail: 1 });
    fireEvent.click(row, { detail: 0 });

    expect(selectEvent.mock.calls[0][3]).toBeUndefined();
    expect(selectEvent.mock.calls[1][3]).toEqual({ focus: true });
  });

  it('asks the grid chip to take focus when a keyboard opens the absence', async () => {
    requests.teamOoo.mockImplementation(async () => teamOooItems());
    setOverlayVisible(true);
    renderList();
    const row = await screen.findByRole('button', { name: /Jackson/ });

    fireEvent.click(row, { detail: 0 });

    expect(focusOccurrence.mock.calls[0][0]).toMatchObject({ focus: true });
    focusOccurrence.mock.calls[0][1]();
    expect(selectEvent.mock.calls[0][3]).toEqual({ focus: true });
  });
});

describe('calendar sidebar booking dialogs', () => {
  beforeEach(() => {
    localStorage.clear();
    booking.navigate.mockClear();
    booking.copy.mockClear();
    booking.calendarReady = true;
    const schedule = newSchedule('UTC');
    booking.profile = {
      id: 'owner',
      name: 'Owner',
      description: '',
      revision: 1,
      schedules: [schedule],
      eventTypes: Array.from({ length: 12 }, (_, index) => ({
        ...newEventType(schedule.id, ['viewer'], false),
        id: `link-${index}`,
        title: `Meeting ${index}`,
        slug: `meeting-${index}`,
        enabled: true,
      })),
    };
  });

  it.each([
    'row',
    'edit',
    'more row',
    'more edit',
    'plus',
    'empty',
    'more create',
  ])('opens the existing dialog in place from %s', async (entry) => {
    if (entry === 'empty' && booking.profile) booking.profile.eventTypes = [];
    render(() => (
      <ViewSidebar.Root>
        <ViewSidebar.Content>
          <CalendarBookingLinksSection />
        </ViewSidebar.Content>
      </ViewSidebar.Root>
    ));
    const user = userEvent.setup();
    if (entry.startsWith('more'))
      await user.click(screen.getByRole('button', { name: /more/i }));
    if (entry === 'row' || entry === 'more row') {
      await user.click(
        screen
          .getAllByRole('button', { name: 'View booking link: Meeting 0' })
          .at(-1)!
      );
      expect(
        await screen.findByRole('dialog', { name: 'Booking link details' })
      ).toBeTruthy();
      await user.click(screen.getByRole('button', { name: 'Edit details' }));
      expect(
        await screen.findByRole('dialog', { name: 'Edit booking link' })
      ).toBeTruthy();
    } else if (entry === 'edit' || entry === 'more edit') {
      await user.click(
        screen
          .getAllByRole('button', { name: 'Edit booking link: Meeting 0' })
          .at(-1)!
      );
      expect(
        await screen.findByRole('dialog', { name: 'Edit booking link' })
      ).toBeTruthy();
    } else {
      const name =
        entry === 'empty'
          ? 'No booking links Create'
          : entry === 'more create'
            ? 'Create booking link'
            : 'New booking link';
      await user.click(screen.getByRole('button', { name }));
      expect(
        await screen.findByRole('dialog', { name: 'New personal booking link' })
      ).toBeTruthy();
    }
    await user.click(screen.getByRole('button', { name: 'Close editor' }));
    expect(
      screen.queryByRole('dialog', {
        name: /booking link details|edit booking link|new personal booking link/i,
      })
    ).toBeNull();
    expect(booking.navigate).not.toHaveBeenCalled();
    if (entry.startsWith('more'))
      expect(
        screen.getByRole('searchbox', { name: 'Booking links' })
      ).toBeTruthy();
  });

  it('keeps copy separate, limits inline rows, and searches all overflow links', async () => {
    render(() => (
      <ViewSidebar.Root>
        <ViewSidebar.Content>
          <CalendarBookingLinksSection />
        </ViewSidebar.Content>
      </ViewSidebar.Root>
    ));
    const user = userEvent.setup();
    expect(
      screen.getAllByRole('button', { name: /^View booking link/ })
    ).toHaveLength(5);
    await user.click(
      screen.getByRole('button', { name: 'Copy link: Meeting 0' })
    );
    expect(booking.copy).toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
    await user.click(screen.getByRole('button', { name: /more/i }));
    await user.type(
      screen.getByRole('searchbox', { name: 'Booking links' }),
      'Meeting 11'
    );
    expect(
      screen.getByRole('button', { name: 'View booking link: Meeting 11' })
    ).toBeTruthy();
    const profile = booking.profile;
    if (!profile) throw new Error('Missing booking profile');
    for (const count of [10, 6, 5]) {
      booking.profile = {
        ...profile,
        eventTypes: profile.eventTypes.slice(0, count),
      };
      setProfileRevision((value) => value + 1);
      expect(
        screen.getByRole('searchbox', { name: 'Booking links' })
      ).toHaveProperty('value', 'Meeting 11');
    }
    await user.clear(screen.getByRole('searchbox', { name: 'Booking links' }));
    expect(
      screen.getAllByRole('button', { name: 'View booking link: Meeting 4' })
    ).toHaveLength(2);
    await user.click(
      screen.getByRole('button', { name: 'Manage all booking links' })
    );
    expect(booking.navigate).toHaveBeenCalledOnce();
  });

  it('waits for calendar prerequisites before opening a new link', async () => {
    booking.calendarReady = undefined;
    if (booking.profile) {
      booking.profile.revision = 0;
      booking.profile.eventTypes = [];
    }
    render(() => (
      <ViewSidebar.Root>
        <CalendarBookingLinksSection />
      </ViewSidebar.Root>
    ));
    const create = screen.getByRole('button', { name: 'New booking link' });
    expect(create).toHaveProperty('disabled', true);
    await userEvent.setup().click(create);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('clears overflow and search when the account changes', async () => {
    render(() => (
      <ViewSidebar.Root>
        <CalendarBookingLinksSection />
      </ViewSidebar.Root>
    ));
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: /more/i }));
    await user.type(
      screen.getByRole('searchbox', { name: 'Booking links' }),
      'Meeting 11'
    );
    requests.userId = 'another-viewer';
    setUserRevision((value) => value + 1);
    await waitFor(() =>
      expect(
        screen.queryByRole('searchbox', { name: 'Booking links' })
      ).toBeNull()
    );
    await user.click(screen.getByRole('button', { name: /more/i }));
    expect(
      screen.getByRole('searchbox', { name: 'Booking links' })
    ).toHaveProperty('value', '');
  });
});

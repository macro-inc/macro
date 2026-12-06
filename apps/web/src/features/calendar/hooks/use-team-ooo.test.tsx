import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import type {
  TeamOutOfOfficeQueriesInput,
  TeamOutOfOfficeQueryOptions,
} from '@queries/calendar/team-ooo';
import type { TeamOutOfOfficeItem } from '@service-storage/generated/schemas/teamOutOfOfficeItem';
import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  useQueries,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createEffect,
  createRoot,
  createSignal,
  For,
  Suspense,
} from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TEAM_OOO_SOURCE_ID } from '../types';
import {
  teamOooWindows,
  useTeamOooEvents,
  useTeamOooMemberSelection,
  useUpcomingTeamOoo,
} from './use-team-ooo';

const requests = vi.hoisted(() => ({
  teamOoo:
    vi.fn<
      (range: CalendarOccurrenceQueryRange) => Promise<TeamOutOfOfficeItem[]>
    >(),
}));
const waiters: (() => void)[] = [];

function when(predicate: () => boolean) {
  return new Promise<void>((resolve) => {
    waiters.push(
      createRoot((dispose) => {
        createEffect(() => {
          if (!predicate()) return;
          dispose();
          resolve();
        });
        return dispose;
      })
    );
  });
}

const [viewer, setViewer] = createSignal('user');
const [team, setTeam] = createSignal<{
  team: { id: string };
  members: { user_id: string }[];
}>();
vi.mock('@core/context/user', () => ({
  useUserId: () => viewer,
}));
vi.mock('@core/user', () => ({
  getDisplayName: () => 'Ada',
  tryMacroId: (id: string) => id,
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    get isSuccess() {
      return team() !== undefined;
    },
    get data() {
      return team();
    },
  }),
}));
vi.mock('./use-calendar-ui-flag', () => ({
  useCalendarTeamOooFlag: () => () => true,
}));
vi.mock('@queries/calendar/team-ooo', () => ({
  useTeamOutOfOfficeQueries: (
    input: Accessor<TeamOutOfOfficeQueriesInput>,
    options?: Accessor<TeamOutOfOfficeQueryOptions>
  ) =>
    useQueries(() => ({
      queries: input().ranges.map((range) => ({
        queryKey: ['team-ooo', input().userId, range],
        queryFn: () => requests.teamOoo(range),
        enabled: options?.().enabled !== false,
      })),
    })),
}));

afterEach(() => {
  cleanup();
  for (const dispose of waiters.splice(0)) dispose();
  requests.teamOoo.mockReset();
  setTeam(undefined);
  setViewer('user');
  vi.useRealTimers();
});

function vacation(range: CalendarOccurrenceQueryRange): TeamOutOfOfficeItem {
  return {
    eventId: 'vacation',
    occurrenceKey: range.startDate,
    ownerId: 'teammate',
    title: 'Vacation',
    time: {
      kind: 'allDay',
      startDate: range.startDate,
      endDate: range.endDate,
    },
  };
}

function TeamOooTitles(props: {
  range: CalendarOccurrenceQueryRange;
  hiddenSourceIds: Accessor<ReadonlySet<string>>;
}) {
  const teamOoo = useTeamOooEvents({
    range: () => props.range,
    isSourceVisible: (sourceId) => !props.hiddenSourceIds().has(sourceId),
  });
  return (
    <ul>
      <For each={teamOoo.events()}>{(event) => <li>{event.title}</li>}</For>
    </ul>
  );
}

describe('useTeamOooMemberSelection', () => {
  it('persists explicit choices independently of the team, viewer, and master switch', () => {
    const firstTeam = {
      team: { id: 'team-one' },
      members: ['user', 'g', 'f', 'e', 'd', 'c', 'b', 'a'].map((user_id) => ({
        user_id,
      })),
    };
    setTeam(firstTeam);
    let selection!: ReturnType<typeof useTeamOooMemberSelection>;
    function Probe() {
      selection = useTeamOooMemberSelection();
      return null;
    }
    const first = render(() => <Probe />);
    expect([...selection.selectedMemberIds()]).toEqual([
      'a',
      'b',
      'c',
      'd',
      'e',
    ]);
    selection.setMembersVisible(['a'], false);
    selection.setMembersVisible(['g'], true);
    expect([...selection.selectedMemberIds()]).toEqual([
      'b',
      'c',
      'd',
      'e',
      'g',
    ]);
    setTeam({ ...firstTeam, team: { id: 'team-two' } });
    expect([...selection.selectedMemberIds()]).toEqual([
      'a',
      'b',
      'c',
      'd',
      'e',
    ]);
    setTeam(firstTeam);
    expect([...selection.selectedMemberIds()]).toEqual([
      'b',
      'c',
      'd',
      'e',
      'g',
    ]);
    setViewer('another-viewer');
    expect([...selection.selectedMemberIds()]).toEqual([
      'a',
      'b',
      'c',
      'd',
      'e',
    ]);
    setViewer('user');
    selection.setMembersVisible(['b', 'c', 'd', 'e', 'g'], false);
    expect(selection.selectedMemberIds().size).toBe(0);
    const persisted = JSON.parse(
      localStorage.getItem('macro:pref:calendar:settings') ?? '{}'
    );
    expect(
      persisted.teamOooMemberSelections[JSON.stringify(['user', 'team-one'])]
    ).toEqual([]);
    first.unmount();
    render(() => <Probe />);
    expect(selection.selectedMemberIds().size).toBe(0);
    selection.setMembersVisible(['g', 'unknown'], true);
    expect([...selection.selectedMemberIds()]).toEqual(['g']);
  });
});
describe('useTeamOooEvents', () => {
  it('filters one member without refetching or hiding other members', async () => {
    const range = localRange(new Date(), 7);
    requests.teamOoo.mockResolvedValue([
      vacation(range),
      { ...vacation(range), eventId: 'other', ownerId: 'other-member' },
    ]);
    const [hidden, setHidden] = createSignal<ReadonlySet<string>>(new Set());
    let data: ReturnType<typeof useTeamOooEvents> | undefined;
    function Harness() {
      data = useTeamOooEvents({
        range: () => range,
        isSourceVisible: (id) => !hidden().has(id),
      });
      return null;
    }
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ));
    await waitFor(() =>
      expect(data?.events().map((event) => event.eventId)).toEqual([
        'other',
        'vacation',
      ])
    );
    const reads = requests.teamOoo.mock.calls.length;
    setHidden(new Set(['team-ooo:teammate']));
    expect(data?.events().map((event) => event.eventId)).toEqual(['other']);
    setHidden(new Set<string>());
    expect(data?.events().map((event) => event.eventId)).toEqual([
      'other',
      'vacation',
    ]);
    expect(requests.teamOoo).toHaveBeenCalledTimes(reads);
    client.clear();
  });
  it('exposes loading and failure only while the overlay is enabled', async () => {
    let reject!: (error: Error) => void;
    requests.teamOoo.mockReturnValue(
      new Promise((_, rejectPromise) => {
        reject = rejectPromise;
      })
    );
    const [visible, setVisible] = createSignal(true);
    const range = localRange(new Date(), 7);
    let data: ReturnType<typeof useTeamOooEvents> | undefined;
    function Harness() {
      data = useTeamOooEvents({
        range: () => range,
        isSourceVisible: () => visible(),
      });
      return null;
    }
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ));
    expect(data?.isPending()).toBe(true);
    await waitFor(() => expect(requests.teamOoo).toHaveBeenCalled());
    reject(new Error('Unavailable'));
    await waitFor(() => expect(data?.isError()).toBe(true));
    expect(data?.events()).toEqual([]);
    setVisible(false);
    expect(data?.isError()).toBe(false);
    expect(data?.isPending()).toBe(false);
  });

  it('retains settled windows after a failed refresh but not for an uncached range', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 9, 23, 12));
    const [range, setRange] = createSignal(
      localRange(new Date(2026, 11, 27), 3)
    );
    requests.teamOoo.mockImplementation(async (window) => [vacation(window)]);
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let data: ReturnType<typeof useTeamOooEvents> | undefined;
    function Harness() {
      data = useTeamOooEvents({ range });
      return null;
    }
    render(() => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ));
    await when(() => data?.events().length === 2);
    const ids = data?.events().map((event) => event.id);

    requests.teamOoo.mockRejectedValueOnce(new Error('Refresh unavailable'));
    await client.refetchQueries({ queryKey: ['team-ooo'] });
    await when(() => data?.isError() === true);
    expect(data?.events().map((event) => event.id)).toEqual(ids);
    expect(data?.eventsById().size).toBe(2);
    expect(data?.isPending()).toBe(false);

    requests.teamOoo.mockRejectedValue(new Error('Range unavailable'));
    setRange(localRange(new Date(2027, 4, 3), 3));
    expect(data?.events()).toEqual([]);
    await when(() => data?.isError() === true);
    expect(data?.events()).toEqual([]);
  });

  it('keeps the overlay when it runs again with the same absences', async () => {
    const range = localRange(new Date(), 7);
    let title = 'Vacation';
    requests.teamOoo.mockImplementation(async () => [
      { ...vacation(range), title },
    ]);
    const [hidden, setHidden] = createSignal<ReadonlySet<string>>(new Set());
    let data: ReturnType<typeof useTeamOooEvents> | undefined;
    function Harness() {
      data = useTeamOooEvents({
        range: () => range,
        isSourceVisible: (id) => !hidden().has(id),
      });
      return null;
    }
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ));
    await when(() => data?.events().length === 1);
    const shown = data?.events();

    setHidden(new Set(['team-ooo:away-from-this-week']));
    expect(data?.events()).toBe(shown);

    title = 'Conference';
    await client.refetchQueries({ queryKey: ['team-ooo'] });
    await when(() => data?.events()[0]?.title === 'Ada: Conference');
    expect(data?.events()).toHaveLength(1);
    client.clear();
  });

  it('drops the overlay and skips the request while team out of office is hidden', async () => {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const end = new Date(start);
    end.setDate(end.getDate() + 7);
    const range = createCalendarOccurrenceQueryRange(start, end);
    requests.teamOoo.mockResolvedValue([vacation(range)]);
    const [hiddenSourceIds, setHiddenSourceIds] = createSignal<
      ReadonlySet<string>
    >(new Set([TEAM_OOO_SOURCE_ID]));
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(() => (
      <QueryClientProvider client={client}>
        <Suspense>
          <TeamOooTitles range={range} hiddenSourceIds={hiddenSourceIds} />
        </Suspense>
      </QueryClientProvider>
    ));

    await Promise.resolve();
    expect(requests.teamOoo).not.toHaveBeenCalled();
    expect(screen.queryByText('Ada: Vacation')).toBeNull();

    setHiddenSourceIds(new Set<string>());
    expect(await screen.findByText('Ada: Vacation')).toBeTruthy();

    setHiddenSourceIds(new Set([TEAM_OOO_SOURCE_ID]));
    await waitFor(() => expect(screen.queryByText('Ada: Vacation')).toBeNull());
  });
});

const localRange = (start: Date, days: number) => {
  const end = new Date(start);
  end.setDate(end.getDate() + days);
  return createCalendarOccurrenceQueryRange(start, end);
};

function allDay(eventId: string, startDate: string, endDate: string) {
  return {
    eventId,
    occurrenceKey: startDate,
    ownerId: 'teammate',
    title: eventId,
    time: { kind: 'allDay', startDate, endDate },
  } satisfies TeamOutOfOfficeItem;
}

describe('teamOooWindows', () => {
  const now = new Date(2026, 9, 23, 12);

  it('gives the pager weeks and the upcoming list shared windows', () => {
    const weeks = [11, 18, 25].map((day) =>
      teamOooWindows(localRange(new Date(2026, 9, day), 7), now)
    );
    const upcoming = teamOooWindows(localRange(new Date(2026, 9, 23), 90), now);

    for (const windows of weeks) {
      expect(
        windows.map((window) => [window.startDate, window.endDate])
      ).toEqual([['2026-09-28', '2026-12-28']]);
    }
    expect(
      upcoming.map((window) => [window.startDate, window.endDate])
    ).toEqual([
      ['2026-09-28', '2026-12-28'],
      ['2026-12-28', '2027-03-29'],
    ]);
  });

  it('covers a viewport that crosses a window boundary with both windows', () => {
    const windows = teamOooWindows(localRange(new Date(2026, 11, 20), 14), now);

    expect(windows.map((window) => [window.startDate, window.endDate])).toEqual(
      [
        ['2026-09-28', '2026-12-28'],
        ['2026-12-28', '2027-03-29'],
      ]
    );
  });

  it('keeps windows inside the supported range', () => {
    const [first] = teamOooWindows(localRange(new Date(2025, 9, 27), 7), now);

    expect(first?.startDate).toBe('2025-10-24');
    expect(first?.endDate).toBe('2025-12-29');
  });
});

describe('shared team out-of-office windows', () => {
  it('requests each window once and shows each consumer only its own range', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 9, 23, 12));
    requests.teamOoo.mockImplementation(async (range) =>
      [
        allDay('This week', '2026-10-23', '2026-10-24'),
        allDay('Across windows', '2026-12-27', '2026-12-29'),
        allDay('January', '2027-01-11', '2027-01-12'),
      ].filter(
        (item) =>
          item.time.startDate < range.endDate &&
          item.time.endDate > range.startDate
      )
    );
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    function Upcoming() {
      const upcoming = useUpcomingTeamOoo();
      return (
        <ol aria-label="Upcoming">
          <For each={upcoming.windows()}>
            {(window) => <li>{window.title}</li>}
          </For>
        </ol>
      );
    }

    render(() => (
      <QueryClientProvider client={client}>
        <Suspense>
          <For each={[11, 18, 25]}>
            {(day) => (
              <TeamOooTitles
                range={localRange(new Date(2026, 9, day), 7)}
                hiddenSourceIds={() => new Set<string>()}
              />
            )}
          </For>
          <Upcoming />
        </Suspense>
      </QueryClientProvider>
    ));

    const upcoming = await screen.findByRole('list', { name: 'Upcoming' });
    await waitFor(() =>
      expect(upcoming.textContent).toBe('This weekAcross windowsJanuary')
    );
    // Three pager weeks and the upcoming list read two windows.
    expect(requests.teamOoo).toHaveBeenCalledTimes(2);
    expect(screen.getAllByText('Ada: This week')).toHaveLength(1);
    expect(screen.queryByText('Ada: January')).toBeNull();
  });
});

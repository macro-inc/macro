import { queryClient } from '@queries/client';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { QueryObserver } from '@tanstack/solid-query';
import { createSignal, type JSX, type ParentProps } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import { useCalendarPreferences } from '../../calendar/utils/preferences';
import type { BookingLinksState } from '../booking-links-search';
import { BookingRange } from '../components/booking-range';
import {
  type SchedulingCapabilities,
  SchedulingProvider,
  type SchedulingSource,
} from '../context/scheduling-context';
import { bookingLinkAgentSeed } from '../core/booking-agent';
import {
  type Booking,
  newEventType,
  newSchedule,
  type SchedulingProfile,
} from '../core/types';
import { refreshBookingLinkResult } from '../queries/agent-sync';
import { schedulingKeys } from '../queries/keys';
import { BookingWorkspaceView } from './booking-workspace-view';

const editorSaves = vi.hoisted((): Promise<void>[] => []);

vi.mock('./insights-view', () => ({ InsightsView: () => <div>Insights</div> }));
vi.mock('./scheduling-mobile-header', () => ({
  SchedulingMobileHeader: () => null,
}));
vi.mock('./event-editor-view', () => ({
  EventEditor: (props: {
    event: SchedulingProfile['eventTypes'][number];
    onSave: (event: SchedulingProfile['eventTypes'][number]) => Promise<void>;
    onCancel: () => void;
  }) => (
    <div>
      <button
        onClick={() => {
          editorSaves.push(
            props.onSave({
              ...props.event,
              title: `${props.event.title} edited`,
            })
          );
        }}
      >
        Save test event
      </button>
      <button onClick={props.onCancel}>Cancel test event</button>
    </div>
  ),
}));

vi.mock('@app/components/view-shell', async () => {
  const { SearchBar } = await import('@app/components/view-shell/SearchBar');
  const Slot = (props: ParentProps) => <div>{props.children}</div>;
  const Item = (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
    <button disabled={props.disabled} onClick={props.onClick}>
      {props.children}
    </button>
  );
  const Nav = (props: ParentProps<{ 'aria-label'?: string }>) => (
    <nav aria-label={props['aria-label']}>{props.children}</nav>
  );
  return {
    SearchBar,
    ViewShell: {
      Root: Slot,
      Aside: Slot,
      Main: Slot,
      TopBar: Slot,
      Header: Slot,
      Content: Slot,
    },
    ViewSidebar: {
      Root: Slot,
      Header: Slot,
      CloseButton: () => null,
      Title: Slot,
      Content: Slot,
      Section: Slot,
      Nav,
      Item,
      Icon: Slot,
      Footer: Slot,
    },
  };
});

vi.mock('@app/components/view-shell/ViewShell', () => ({
  ViewShell: {
    TopBar: (props: ParentProps) => <div>{props.children}</div>,
  },
}));

vi.mock('@app/components/view-shell/ViewSidebar', () => ({
  ViewSidebar: {
    Icon: (props: ParentProps) => <span>{props.children}</span>,
    Trailing: (props: ParentProps) => <span>{props.children}</span>,
  },
}));

beforeEach(() => {
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
  vi.stubGlobal('CSS', { escape: (value: string) => value });
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(async () => {
  await Promise.all(editorSaves.splice(0));
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const future = (hours: number) =>
  new Date(Date.now() + hours * 3_600_000).toISOString();

/** A confirmed team meeting hosted by a teammate, not the signed-in user. */
const teammateBooking: Booking = {
  id: 'booking',
  eventTypeId: 'same-event-id',
  title: 'Team planning',
  name: 'Guest',
  email: 'guest@example.com',
  startsAt: future(24),
  endsAt: future(25),
  timeZone: 'UTC',
  hosts: ['teammate'],
  status: 'confirmed',
  attendance: 'unknown',
  rescheduleCount: 0,
  rescheduledAt: null,
  location: '',
  answers: {},
};

function fixture(
  team = { canEdit: true, canManageBookings: true },
  personal: { canTakeBookings: boolean; saved: boolean } = {
    canTakeBookings: true,
    saved: true,
  }
) {
  const sources = new Map<string, SchedulingSource>();
  const saves = vi.fn();
  const createBookingLinkWithAgent = vi.fn(async () => {});
  const connectCalendar = vi.fn();
  let leave!: (signal: AbortSignal) => boolean | Promise<boolean>;
  let focusSearch: (() => boolean) | undefined;
  const createSource: SchedulingCapabilities['createSource'] = (scope) => {
    const schedule = { ...newSchedule('UTC'), id: 'same-schedule-id' };
    // Identical IDs ensure actions are routed by owner, not accidental ID matching.
    const event = {
      ...newEventType(schedule.id, ['user'], !!scope().teamId),
      id: 'same-event-id',
      enabled: true,
      title: scope().teamId ? 'Team planning' : 'Personal catch-up',
      slug: 'meeting',
    };
    const unsaved = !scope().teamId && !personal.saved;
    const [profile, setProfile] = createSignal<SchedulingProfile>({
      id: scope().id,
      name: scope().name,
      description: '',
      schedules: unsaved ? [] : [schedule],
      defaultScheduleId: unsaved ? undefined : schedule.id,
      eventTypes: unsaved ? [] : [event],
      revision: unsaved ? 0 : 1,
    });
    const [saving, setSaving] = createSignal(false);
    const source: SchedulingSource = {
      profile,
      bookings: () =>
        scope().teamId
          ? [
              teammateBooking,
              {
                ...teammateBooking,
                id: 'hosted',
                name: 'Own guest',
                hosts: ['user'],
              },
            ]
          : [],
      loading: () => false,
      error: () => undefined,
      saving,
      save: async (next) => {
        setSaving(true);
        try {
          await saves(scope().id, next);
          setProfile(next);
        } finally {
          setSaving(false);
        }
      },
      approve: async () => {},
      cancel: async () => {},
      loadInsights: async () => [],
      setAttendance: async () => {},
      reload: () => {},
    };
    sources.set(scope().id, source);
    return source;
  };
  const [search, setSearch] = createStore<BookingLinksState>({
    tab: 'links',
    owner: '',
  });
  const onSearchChange = vi.fn((patch: Partial<BookingLinksState>) =>
    setSearch(patch)
  );
  render(() => (
    <SchedulingProvider
      value={{
        scopes: () => [
          {
            id: 'personal',
            name: 'Personal',
            canEdit: true,
            canManageBookings: true,
          },
          { id: 'team', name: 'Design', teamId: 'team', ...team },
        ],
        members: () => [],
        bookingAccounts: () => [],
        canTakeBookings: () => personal.canTakeBookings,
        connectCalendar,
        userId: () => 'user',
        createSource,
        copyLink: async () => {},
        link: (p, slug) => `/book/${p.id}/${slug ?? ''}`,
        openTeamSettings: () => {},
        manageBooking: async () => {},
        createBookingLinkWithAgent,
      }}
    >
      <BookingWorkspaceView
        search={search}
        onSearchChange={onSearchChange}
        registerBeforeLeave={(guard) => {
          leave = guard;
        }}
        registerSearchFocus={(focus) => (focusSearch = focus)}
      />
    </SchedulingProvider>
  ));
  return {
    sources,
    saves,
    createBookingLinkWithAgent,
    connectCalendar,
    search,
    setSearch,
    onSearchChange,
    leave: (signal = new AbortController().signal) => leave(signal),
    focusSearch: () => focusSearch?.() ?? false,
  };
}

it('keeps out-of-scale booking horizons until the slider moves below the cap', () => {
  const [draft, setDraft] = createStore(
    newEventType('schedule', ['user'], false)
  );
  const update = vi.fn();
  render(() => (
    <BookingRange
      draft={draft}
      disabled={false}
      onUpdate={(key, value) => {
        update(key, value);
        setDraft({ ...draft, [key]: value });
      }}
    />
  ));
  const thumb = screen.getByRole('slider', { name: 'Latest booking time' });
  const exact = screen.getByRole('spinbutton', {
    name: "What's the latest someone can book? exact value",
  });
  for (const key of ['ArrowUp', 'ArrowRight', 'PageUp', 'End']) {
    fireEvent.keyDown(thumb, { key });
    expect(draft.horizonDays).toBe(60);
    expect(exact).toHaveProperty('value', '60');
  }
  expect(update).not.toHaveBeenCalled();
  fireEvent.keyDown(thumb, { key: 'ArrowDown' });
  expect(draft.horizonDays).toBe(29);
  setDraft('horizonDays', 60);
  fireEvent.keyDown(thumb, { key: 'Home' });
  expect(draft.horizonDays).toBe(1);
});

it('opens manual creation on Booking links without a redundant navigation', async () => {
  const { setSearch, onSearchChange } = fixture();
  setSearch({ tab: 'page' });
  fireEvent.input(screen.getByRole('textbox', { name: 'Display name' }), {
    target: { value: 'Retained draft' },
  });
  setSearch({ tab: 'links' });
  fireEvent.click(screen.getByRole('button', { name: 'New booking link' }));
  expect(
    await screen.findByRole('button', { name: 'Save test event' })
  ).toBeTruthy();
  expect(onSearchChange).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel test event' }));
  setSearch({ tab: 'page' });
  expect(screen.getByRole('textbox', { name: 'Display name' })).toHaveProperty(
    'value',
    'Retained draft'
  );
});

it('keeps agent creation scoped to the selected editable owner', async () => {
  const { createBookingLinkWithAgent } = fixture();
  const openAgentCreation = () =>
    fireEvent.click(screen.getByRole('button', { name: 'Create with agent' }));
  await openAgentCreation();
  expect(createBookingLinkWithAgent).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: 'personal', name: 'Personal' })
  );
  const owners = await screen.findByRole('navigation', {
    name: 'Booking calendar owner',
  });
  fireEvent.click(within(owners).getByRole('button', { name: 'Design' }));
  await openAgentCreation();
  expect(createBookingLinkWithAgent).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: 'team', teamId: 'team' })
  );
  const seed = bookingLinkAgentSeed({ name: 'Design', teamId: 'team' });
  expect(seed.input).toContain('Design');
  expect(seed.instructions).toContain('"teamId":"team"');
  expect(seed.instructions).toContain('wait for explicit approval');
  expect(bookingLinkAgentSeed({ name: 'Personal' }).instructions).toContain(
    '"type":"personal"'
  );
});

it('does not offer agent creation for a read-only owner', () => {
  fixture({ canEdit: false, canManageBookings: false });
  const owners = screen.getByRole('navigation', {
    name: 'Booking calendar owner',
  });
  fireEvent.click(within(owners).getByRole('button', { name: 'Design' }));
  expect(
    screen.queryByRole('button', { name: 'Create with agent' })
  ).toBeNull();
});

it('resolves retained page drafts before starting an agent session', async () => {
  const { createBookingLinkWithAgent, setSearch } = fixture();
  setSearch({ tab: 'page' });
  fireEvent.input(screen.getByRole('textbox', { name: 'Display name' }), {
    target: { value: 'Retained draft' },
  });
  // Same-view history can reveal Booking links while retaining a page draft.
  setSearch({ tab: 'links' });
  fireEvent.click(screen.getByRole('button', { name: 'Create with agent' }));
  let dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  expect(createBookingLinkWithAgent).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole('button', { name: 'Keep editing' }));
  await waitFor(() =>
    expect(
      screen.getByRole('button', { name: 'Create with agent' })
    ).toHaveProperty('disabled', false)
  );
  expect(createBookingLinkWithAgent).not.toHaveBeenCalled();
  setSearch({ tab: 'page' });
  expect(screen.getByRole('textbox', { name: 'Display name' })).toHaveProperty(
    'value',
    'Retained draft'
  );
  setSearch({ tab: 'links' });
  fireEvent.click(screen.getByRole('button', { name: 'Create with agent' }));
  dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  expect(createBookingLinkWithAgent).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole('button', { name: 'Discard' }));
  await waitFor(() =>
    expect(createBookingLinkWithAgent).toHaveBeenCalledOnce()
  );
});

it('waits for a successful draft save before starting an agent session', async () => {
  const { createBookingLinkWithAgent, saves, sources, setSearch } = fixture();
  setSearch({ tab: 'page' });
  fireEvent.input(screen.getByRole('textbox', { name: 'Display name' }), {
    target: { value: 'Saved before agent' },
  });
  setSearch({ tab: 'links' });
  saves.mockRejectedValueOnce(new Error('Offline'));
  fireEvent.click(screen.getByRole('button', { name: 'Create with agent' }));
  const dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
  expect((await within(dialog).findByRole('alert')).textContent).toBe(
    'Offline'
  );
  expect(createBookingLinkWithAgent).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
  await waitFor(() =>
    expect(createBookingLinkWithAgent).toHaveBeenCalledOnce()
  );
  expect(sources.get('personal')?.profile()?.name).toBe('Saved before agent');
});

it('switches owners and keeps link actions and editing within their owner', async () => {
  const { sources, saves } = fixture();
  const owners = screen.getByRole('navigation', {
    name: 'Booking calendar owner',
  });
  const personal = screen
    .getByRole('button', { name: 'Personal catch-up' })
    .closest('article')!;
  const open = vi.spyOn(window, 'open').mockReturnValue(null);
  fireEvent.keyDown(
    within(personal).getByRole('button', {
      name: 'Link actions for Personal catch-up',
    }),
    { key: 'ArrowDown' }
  );
  fireEvent.keyDown(
    await screen.findByRole('menuitem', { name: 'Open in new tab' }),
    { key: 'Enter' }
  );
  expect(open).toHaveBeenLastCalledWith(
    '/book/personal/meeting',
    '_blank',
    'noopener,noreferrer'
  );

  fireEvent.click(within(owners).getByRole('button', { name: 'Design' }));
  const team = screen
    .getByRole('button', { name: 'Team planning' })
    .closest('article')!;
  expect(screen.getByText('Team · Design')).toBeTruthy();
  fireEvent.keyDown(
    within(team).getByRole('button', {
      name: 'Link actions for Team planning',
    }),
    { key: 'ArrowDown' }
  );
  fireEvent.keyDown(
    await screen.findByRole('menuitem', { name: 'Open in new tab' }),
    { key: 'Enter' }
  );
  expect(open).toHaveBeenLastCalledWith(
    '/book/team/meeting',
    '_blank',
    'noopener,noreferrer'
  );
  fireEvent.click(within(team).getByRole('switch'));
  await waitFor(() => expect(saves).toHaveBeenCalledOnce());
  expect(sources.get('team')!.profile()!.eventTypes[0].enabled).toBe(false);
  expect(sources.get('personal')!.profile()!.eventTypes[0].enabled).toBe(true);

  fireEvent.click(screen.getByRole('button', { name: 'Team planning' }));
  const details = await screen.findByRole('dialog', {
    name: 'Booking link details',
  });
  expect(within(details).getByText('Paused')).toBeTruthy();
  expect(within(details).queryByRole('button', { name: 'Next' })).toBeNull();
  expect(
    within(details).queryByRole('button', { name: 'Save test event' })
  ).toBeNull();
  expect(saves).toHaveBeenCalledOnce();
  fireEvent.click(
    within(details).getByRole('button', { name: 'Edit booking link' })
  );
  await screen.findByRole('button', { name: 'Save test event' });
  fireEvent.click(screen.getByRole('button', { name: 'Save test event' }));
  await screen.findByRole('button', { name: 'Team planning edited' });
  expect(sources.get('personal')!.profile()!.eventTypes[0].title).toBe(
    'Personal catch-up'
  );
  fireEvent.click(within(owners).getByRole('button', { name: 'Personal' }));
  expect(
    screen.getByRole('button', { name: 'Personal catch-up' })
  ).toBeTruthy();
});

it('searches the selected owner and preserves read-only team access', async () => {
  const { saves } = fixture({ canEdit: false, canManageBookings: false });
  const owners = screen.getByRole('navigation', {
    name: 'Booking calendar owner',
  });
  fireEvent.click(within(owners).getByRole('button', { name: 'Design' }));
  const team = screen
    .getByRole('button', { name: 'Team planning' })
    .closest('article')!;
  expect(within(team).getByRole('switch').hasAttribute('disabled')).toBe(true);
  expect(
    within(team).queryByRole('button', { name: 'Options for Team planning' })
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'New booking link' })).toBeNull();
  fireEvent.click(within(team).getByRole('button', { name: 'Team planning' }));
  const details = await screen.findByRole('dialog', {
    name: 'Booking link details',
  });
  expect(within(details).getByText('Team planning')).toBeTruthy();
  expect(within(details).getByText('Title', { exact: true }).tagName).toBe(
    'DT'
  );
  expect(
    within(details).getByText('Description', { exact: true }).tagName
  ).toBe('DT');
  const linkField = within(details).getByText('Link', { exact: true })
    .parentElement!;
  expect(within(linkField).getByText('/book/team/meeting')).toBeTruthy();
  expect(
    within(linkField).getByRole('button', { name: 'Copy booking link' })
  ).toBeTruthy();
  expect(
    within(details).queryByRole('button', { name: 'Edit booking link' })
  ).toBeNull();
  expect(within(details).queryByRole('switch')).toBeNull();
  expect(saves).not.toHaveBeenCalled();
  expect(within(details).queryByRole('button', { name: 'Close' })).toBeNull();
  fireEvent.click(
    within(details).getByRole('button', { name: 'Close booking link details' })
  );
  await waitFor(() => {
    expect(
      screen.queryByRole('dialog', { name: 'Booking link details' })
    ).toBeNull();
    expect(document.activeElement).toBe(
      within(team).getByRole('button', { name: 'Team planning' })
    );
  });
  fireEvent.click(screen.getByRole('button', { name: 'Search booking links' }));
  const search = screen.getByRole('searchbox', {
    name: 'Search booking links',
  });
  fireEvent.input(search, { target: { value: 'Design' } });
  expect(
    screen.queryByRole('button', { name: 'Personal catch-up' })
  ).toBeNull();
  expect(screen.getByRole('button', { name: 'Team planning' })).toBeTruthy();
  fireEvent.input(search, { target: { value: 'unmatched' } });
  expect(screen.queryByRole('button', { name: 'Team planning' })).toBeNull();
  fireEvent.input(search, { target: { value: '' } });
  fireEvent.click(within(owners).getByRole('button', { name: 'Personal' }));
  fireEvent.click(screen.getByRole('button', { name: 'New booking link' }));
  expect(screen.getByRole('button', { name: 'Save test event' })).toBeTruthy();
  expect(
    screen.getByRole('button', { name: 'Personal catch-up' })
  ).toBeTruthy();
});

it('creates a link for the chosen owner without replacing other owners', async () => {
  const { sources } = fixture();
  const owners = screen.getByRole('navigation', {
    name: 'Booking calendar owner',
  });
  fireEvent.click(within(owners).getByRole('button', { name: 'Design' }));
  fireEvent.click(screen.getByRole('button', { name: 'New booking link' }));
  await screen.findByRole('button', { name: 'Save test event' });
  fireEvent.click(screen.getByRole('button', { name: 'Save test event' }));
  await waitFor(() =>
    expect(sources.get('team')!.profile()!.eventTypes).toHaveLength(2)
  );
  expect(sources.get('personal')!.profile()!.eventTypes).toHaveLength(1);
  expect(sources.get('personal')!.profile()!.name).toBe('Personal');
  fireEvent.click(within(owners).getByRole('button', { name: 'Personal' }));
  expect(
    screen.getByRole('button', { name: 'Personal catch-up' })
  ).toBeTruthy();
});

it('reverts booking page edits and guards tab and owner switching', async () => {
  const { sources } = fixture();
  const tabs = screen.getByRole('navigation', { name: 'Booking tabs' });
  fireEvent.click(within(tabs).getByRole('button', { name: 'Booking page' }));
  const name = screen.getByRole('textbox', { name: 'Display name' });
  const introduction = screen.getByRole('textbox', { name: 'Introduction' });
  expect(
    screen.queryByRole('button', { name: 'Revert booking page changes' })
  ).toBeNull();
  fireEvent.input(name, { target: { value: 'Draft' } });
  fireEvent.input(introduction, { target: { value: 'Draft introduction' } });
  fireEvent.click(
    screen.getByRole('button', { name: 'Revert booking page changes' })
  );
  expect(name).toHaveProperty('value', 'Personal');
  expect(introduction).toHaveProperty('value', '');
  fireEvent.input(name, { target: { value: 'Draft' } });
  fireEvent.input(name, { target: { value: 'Personal' } });
  expect(
    screen.queryByRole('button', { name: 'Revert booking page changes' })
  ).toBeNull();
  fireEvent.input(name, { target: { value: 'Draft' } });
  fireEvent.click(within(tabs).getByRole('button', { name: 'Insights' }));
  let dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Keep editing' }));
  expect(name).toHaveProperty('value', 'Draft');
  fireEvent.click(
    within(
      screen.getByRole('navigation', { name: 'Booking calendar owner' })
    ).getByRole('button', { name: 'Design' })
  );
  dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Discard' }));
  await waitFor(() =>
    expect(
      screen.getByRole('textbox', { name: 'Display name' })
    ).toHaveProperty('value', 'Design')
  );
  expect(sources.get('personal')!.profile()!.name).toBe('Personal');
});

it('retains failed leave saves and resumes navigation only after saving', async () => {
  const { sources, saves, leave } = fixture();
  fireEvent.click(
    within(screen.getByRole('navigation', { name: 'Booking tabs' })).getByRole(
      'button',
      { name: 'Booking page' }
    )
  );
  fireEvent.input(screen.getByRole('textbox', { name: 'Display name' }), {
    target: { value: 'Saved after retry' },
  });
  const unload = new Event('beforeunload', { cancelable: true });
  window.dispatchEvent(unload);
  expect(unload.defaultPrevented).toBe(true);
  saves.mockRejectedValueOnce(new Error('Offline'));
  const result = leave();
  const dialog = await screen.findByRole('dialog', {
    name: 'Save booking page changes?',
  });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
  expect((await within(dialog).findByRole('alert')).textContent).toBe(
    'Offline'
  );
  expect(
    screen.getByRole('textbox', { name: 'Display name', hidden: true })
  ).toHaveProperty('value', 'Saved after retry');
  fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
  expect(await result).toBe(true);
  expect(sources.get('personal')!.profile()!.name).toBe('Saved after retry');
  expect(leave()).toBe(true);
  const cleanUnload = new Event('beforeunload', { cancelable: true });
  window.dispatchEvent(cleanUnload);
  expect(cleanUnload.defaultPrevented).toBe(false);
});

it('lets a team member edit booking links and manage only the meetings they host', async () => {
  fixture({ canEdit: true, canManageBookings: false });
  fireEvent.click(
    within(
      screen.getByRole('navigation', { name: 'Booking calendar owner' })
    ).getByRole('button', { name: 'Design' })
  );
  expect(screen.getByRole('button', { name: 'New booking link' })).toBeTruthy();

  fireEvent.click(
    within(screen.getByRole('navigation', { name: 'Booking tabs' })).getByRole(
      'button',
      { name: 'Bookings' }
    )
  );
  fireEvent.click(
    await screen.findByRole('button', {
      name: /^Team planning with Guest,/,
    })
  );
  let dialog = await screen.findByRole('dialog', { name: 'Booking details' });
  expect(within(dialog).queryByRole('button', { name: 'Cancel' })).toBeNull();
  expect(
    within(dialog).queryByRole('button', { name: 'Reschedule' })
  ).toBeNull();
  fireEvent.click(
    within(dialog).getByRole('button', { name: 'Close booking details' })
  );
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: 'Booking details' })).toBeNull()
  );

  fireEvent.click(
    screen.getByRole('button', {
      name: /^Team planning with Own guest,/,
    })
  );
  dialog = await screen.findByRole('dialog', { name: 'Booking details' });
  expect(within(dialog).getByRole('button', { name: 'Cancel' })).toBeTruthy();
  expect(
    within(dialog).getByRole('button', { name: 'Reschedule' })
  ).toBeTruthy();
});

it('refreshes only the matching profile behind an agent result and skips old history', async () => {
  const personal = schedulingKeys.settings('agent-personal').queryKey;
  const team = schedulingKeys.settings('agent-team').queryKey;
  const profile: SchedulingProfile = {
    id: 'profile-personal',
    revision: 4,
    name: 'Personal',
    description: '',
    schedules: [],
    eventTypes: [],
  };
  try {
    queryClient.setQueryData(personal, profile);
    queryClient.setQueryData(team, { ...profile, id: 'profile-team' });
    await refreshBookingLinkResult({ profileId: profile.id, revision: 5 });
    expect(queryClient.getQueryState(personal)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(team)?.isInvalidated).toBe(false);
    queryClient.setQueryData(personal, { ...profile, revision: 5 });
    await refreshBookingLinkResult({ profileId: profile.id, revision: 5 });
    await refreshBookingLinkResult({ profileId: profile.id, revision: 3 });
    expect(queryClient.getQueryState(personal)?.isInvalidated).toBe(false);
  } finally {
    queryClient.removeQueries({ queryKey: personal, exact: true });
    queryClient.removeQueries({ queryKey: team, exact: true });
  }
});

it.each([undefined, 4, 5, 6])(
  'supersedes pre-mutation reads without duplicate refreshes (cached revision: %s)',
  async (cachedRevision) => {
    const queryKey = schedulingKeys.settings('agent-in-flight').queryKey;
    const profile: SchedulingProfile = {
      id: 'profile-in-flight',
      revision: 4,
      name: 'Personal',
      description: '',
      schedules: [],
      eventTypes: [],
    };
    const latestRevision = Math.max(cachedRevision ?? 0, 5);
    let finishOldRead!: (profile: SchedulingProfile) => void;
    const oldRead = new Promise<SchedulingProfile>((resolve) => {
      finishOldRead = resolve;
    });
    const read = vi
      .fn()
      .mockImplementationOnce(() => oldRead)
      .mockResolvedValue({ ...profile, revision: latestRevision });
    if (cachedRevision !== undefined)
      queryClient.setQueryData(queryKey, {
        ...profile,
        revision: cachedRevision,
      });
    const observer = new QueryObserver(queryClient, {
      queryKey,
      queryFn: read,
      staleTime: 0,
    });
    const unsubscribe = observer.subscribe(() => {});
    try {
      expect(read).toHaveBeenCalledTimes(1);
      const result = { profileId: profile.id, revision: 5 };
      await Promise.all([
        refreshBookingLinkResult(result),
        refreshBookingLinkResult(result),
      ]);
      finishOldRead(profile);
      await oldRead;
      expect(read).toHaveBeenCalledTimes(2);
      expect(
        queryClient.getQueryData<SchedulingProfile>(queryKey)?.revision
      ).toBe(latestRevision);
    } finally {
      unsubscribe();
      queryClient.removeQueries({ queryKey, exact: true });
    }
  }
);

it('consumes Calendar booking-link creation once and keeps it unsaved until Save', async () => {
  const { setSearch, search, onSearchChange, saves } = fixture();
  setSearch({ createBookingLink: true, tab: 'availability' });
  expect(
    await screen.findByRole('button', { name: 'Save test event' })
  ).toBeTruthy();
  expect(search.createBookingLink).toBe(false);
  expect(search.tab).toBe('links');
  expect(onSearchChange).toHaveBeenCalledWith({
    createBookingLink: false,
    tab: 'links',
  });
  expect(saves).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel test event' }));
  expect(screen.queryByRole('button', { name: 'Save test event' })).toBeNull();
  expect(saves).not.toHaveBeenCalled();
});

it('points a person without a calendar at connecting one instead of a booking link', async () => {
  const { connectCalendar, setSearch, search, saves } = fixture(undefined, {
    canTakeBookings: false,
    saved: false,
  });
  expect(
    screen.getByRole('heading', { name: 'Connect your calendar' })
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'New booking link' })).toBeNull();
  expect(
    screen.queryByRole('button', { name: 'Create with agent' })
  ).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Connect calendar' }));
  expect(connectCalendar).toHaveBeenCalledOnce();

  // Calendar's New booking link lands on the same prompt, not an editor.
  setSearch({ createBookingLink: true, tab: 'availability' });
  expect(search.createBookingLink).toBe(false);
  expect(search.tab).toBe('links');
  expect(screen.queryByRole('button', { name: 'Save test event' })).toBeNull();
  expect(saves).not.toHaveBeenCalled();
});

it('points Availability and Booking page at connecting a calendar too', () => {
  const { connectCalendar, setSearch, saves } = fixture(undefined, {
    canTakeBookings: false,
    saved: false,
  });
  setSearch({ tab: 'availability' });
  expect(
    screen.getByRole('heading', { name: 'Connect your calendar' })
  ).toBeTruthy();
  expect(screen.queryByText('Set your working hours')).toBeNull();
  expect(
    screen.queryByText('Create a schedule to start accepting bookings.')
  ).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Connect calendar' }));
  expect(connectCalendar).toHaveBeenCalledOnce();

  setSearch({ tab: 'page' });
  expect(
    screen.getByRole('heading', { name: 'Connect your calendar' })
  ).toBeTruthy();
  expect(screen.queryByRole('textbox', { name: 'Display name' })).toBeNull();
  expect(
    screen.queryByRole('button', { name: 'Save booking page' })
  ).toBeNull();
  expect(screen.queryByRole('button', { name: 'Copy link' })).toBeNull();
  expect(saves).not.toHaveBeenCalled();
});

it('offers no search over the connect prompt', () => {
  const { setSearch, focusSearch } = fixture(undefined, {
    canTakeBookings: false,
    saved: false,
  });
  expect(
    screen.queryByRole('button', { name: 'Search booking links' })
  ).toBeNull();
  expect(focusSearch()).toBe(false);
  setSearch({ tab: 'availability' });
  expect(screen.queryByRole('button', { name: 'Search schedules' })).toBeNull();
  expect(focusSearch()).toBe(false);
  setSearch({ tab: 'bookings' });
  expect(screen.getByRole('button', { name: 'Search bookings' })).toBeTruthy();
  expect(focusSearch()).toBe(true);
  setSearch({ tab: 'links' });
  expect(focusSearch()).toBe(false);
});

it('keeps a saved booking page’s tabs after its calendars are gone', () => {
  const { setSearch } = fixture(undefined, {
    canTakeBookings: false,
    saved: true,
  });
  setSearch({ tab: 'availability' });
  expect(
    screen.queryByRole('heading', { name: 'Connect your calendar' })
  ).toBeNull();
  expect(screen.getByRole('button', { name: 'Search schedules' })).toBeTruthy();
  setSearch({ tab: 'page' });
  expect(
    screen.queryByRole('heading', { name: 'Connect your calendar' })
  ).toBeNull();
  expect(screen.getByRole('textbox', { name: 'Display name' })).toBeTruthy();
});

it('keeps a saved booking page’s links after its calendars are gone', () => {
  fixture(undefined, { canTakeBookings: false, saved: true });
  expect(
    screen.queryByRole('heading', { name: 'Connect your calendar' })
  ).toBeNull();
  expect(screen.getByText('Personal catch-up')).toBeTruthy();
});

it('shows availability hours on the calendar’s 24-hour clock', async () => {
  const [, setPreferences] = useCalendarPreferences();
  setPreferences('timeFormat', '24-hour');
  onTestFinished(() => setPreferences('timeFormat', '12-hour'));
  const { setSearch } = fixture();
  setSearch({ tab: 'availability' });
  expect((await screen.findAllByText(/09:00–17:00/)).length).toBeGreaterThan(0);
  expect(screen.queryByText(/9:00 AM/)).toBeNull();
});

it('keeps availability hours on a 12-hour calendar’s clock', async () => {
  const [, setPreferences] = useCalendarPreferences();
  setPreferences('timeFormat', '12-hour');
  const { setSearch } = fixture();
  setSearch({ tab: 'availability' });
  expect(
    (await screen.findAllByText(/9:00 AM–5:00 PM/)).length
  ).toBeGreaterThan(0);
});

it('shows the owner’s bookings on the calendar’s 24-hour clock', async () => {
  const [, setPreferences] = useCalendarPreferences();
  setPreferences('timeFormat', '24-hour');
  onTestFinished(() => setPreferences('timeFormat', '12-hour'));
  fixture();
  fireEvent.click(
    within(
      screen.getByRole('navigation', { name: 'Booking calendar owner' })
    ).getByRole('button', { name: 'Design' })
  );
  fireEvent.click(
    within(screen.getByRole('navigation', { name: 'Booking tabs' })).getByRole(
      'button',
      { name: 'Bookings' }
    )
  );
  const card = await screen.findByRole('button', {
    name: /^Team planning with Guest,/,
  });
  const clock = (hour12: boolean) =>
    new Intl.DateTimeFormat(undefined, {
      timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      hour: 'numeric',
      minute: '2-digit',
      hour12,
    }).format(new Date(teammateBooking.startsAt));
  expect(clock(false)).not.toBe(clock(true));
  expect(screen.getAllByText(clock(false)).length).toBeGreaterThan(0);
  expect(screen.queryAllByText(clock(true))).toHaveLength(0);

  fireEvent.click(card);
  const dialog = await screen.findByRole('dialog', { name: 'Booking details' });
  expect(dialog.textContent).toContain(clock(false));
  expect(dialog.textContent).not.toContain(clock(true));
});

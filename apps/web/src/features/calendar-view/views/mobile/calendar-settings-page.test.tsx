/**
 * @vitest-environment jsdom
 */

import type { CalendarSource } from '@app/features/calendar/types';
import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MobileCalendarSettingsPage } from './calendar-settings-page';

const SOURCES: CalendarSource[] = [
  {
    id: 'own-primary',
    name: 'Calendar',
    color: '#0000ff',
    emailAddress: 'owner@example.com',
    emailLinkId: 'link-owner',
    isPrimary: true,
  },
  {
    id: 'own-holidays',
    name: 'Holidays',
    color: '#00ff00',
    emailAddress: 'owner@example.com',
    emailLinkId: 'link-owner',
    isSubscription: true,
  },
  {
    id: 'web-feed',
    name: 'Team feed',
    color: '#ff0000',
    emailAddress: 'other@example.com',
    emailLinkId: 'link-other',
    isSubscription: true,
  },
];

type BusyChange = {
  userId: string;
  calendarIds: string[];
  contributesToAvailability: boolean;
};

const state = vi.hoisted(() => ({
  mutate: vi.fn<(change: BusyChange) => void>(),
  weekStartsOn: vi.fn(),
  startTime: vi.fn(),
  timeFormat: vi.fn(),
  sharing: vi.fn(),
  sharingEnabled: false,
}));
const { passThrough } = vi.hoisted(() => ({
  passThrough: (props: { children?: JSX.Element }) => (
    <div>{props.children}</div>
  ),
}));

vi.mock('./calendar-time-zone-settings', () => ({
  CalendarTimeZoneSettingsGroup: () => null,
}));
vi.mock('@app/components/view-shell', () => ({
  ViewShell: {
    Root: passThrough,
    Main: passThrough,
    TopBarTitle: passThrough,
    TopBar: (props: { navigation?: JSX.Element; children?: JSX.Element }) => (
      <div>
        {props.navigation}
        {props.children}
      </div>
    ),
  },
}));
vi.mock('@app/features/calendar/components/CalendarSettingsDropdown', () => ({
  createCalendarSettingsControls: () => ({
    calendarView: {
      sources: () => SOURCES,
      displaySettings: {
        showWeekends: true,
        weekStartsOn: 0,
        timeFormat: '12-hour',
      },
    },
    accounts: () => [],
    changeShowWeekends: () => {},
    changeWeekStartsOn: state.weekStartsOn,
    changeTimeFormat: state.timeFormat,
    runAccountAction: () => {},
    connectAnotherAccount: () => {},
    turnOffTarget: () => null,
    clearTurnOffTarget: () => {},
  }),
}));
vi.mock('@app/features/calendar/components/TurnOffCalendarDialog', () => ({
  TurnOffCalendarDialog: () => null,
}));
vi.mock('@app/features/calendar/availability/settings', () => ({
  useAvailabilitySettings: () => ({
    settings: () => ({
      startTime: '09:00',
      endTime: '18:00',
      excludeWeekends: false,
    }),
    setStartTime: state.startTime,
    setEndTime: () => {},
    setExcludeWeekends: () => {},
  }),
}));
vi.mock('@app/features/calendar/utils/preferences', () => ({
  useCalendarPreferences: () => [
    { showNextMeetingBadge: true, timeFormat: '12-hour' },
    () => {},
  ],
}));
vi.mock('@app/features/calendar-team/calendar-team', () => ({
  useCalendarTeamSettings: () => ({
    enabled: () => state.sharingEnabled,
    hasTeam: true,
    sharing: 'busy_only',
    onChange: state.sharing,
  }),
}));
vi.mock('@app/features/calendar-team/components/team-sharing-settings', () => ({
  calendarSharingOptions: () => [
    {
      id: 'busy_only',
      name: 'Busy blocks',
      description: 'Share only availability',
    },
    { id: 'all', name: 'Event details', description: 'Share event details' },
    { id: 'none', name: 'Nothing', description: 'Do not share calendar data' },
  ],
}));
vi.mock('@app/observability/flow', () => ({ usePending: () => {} }));
vi.mock('@components/app/mobile-header/mobile-header', () => ({
  MobileHeader: {
    Back: (props: { onBack: () => void }) => (
      <button type="button" onClick={() => props.onBack()}>
        Back
      </button>
    ),
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: () => {} },
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user-1' }));
vi.mock('@core/mobile/androidBack', () => ({
  useAndroidBackNavigation: () => {},
}));
vi.mock('@queries/calendar/availability', () => ({
  useAvailabilityCalendarsQuery: () => ({
    isLoading: false,
    isError: false,
    isSuccess: true,
    data: {
      calendars: SOURCES.map((source) => ({
        calendarId: source.id,
        contributesToAvailability: true,
      })),
    },
  }),
  useSetAvailabilityCalendarMutation: () => ({
    isPending: false,
    mutate: state.mutate,
  }),
}));

afterEach(() => {
  cleanup();
  state.mutate.mockClear();
  state.weekStartsOn.mockClear();
  state.startTime.mockClear();
  state.timeFormat.mockClear();
  state.sharing.mockClear();
  state.sharingEnabled = false;
});

function openBusyCalendars() {
  const result = render(() => <MobileCalendarSettingsPage onBack={() => {}} />);
  fireEvent.click(result.getByRole('button', { name: /Busy calendars/ }));
  return result;
}

describe('MobileCalendarSettingsPage Busy calendars', () => {
  it('marks subscription calendars and leaves the others unmarked', () => {
    const { getByRole } = openBusyCalendars();
    expect(
      getByRole('checkbox', { name: 'Holidays Subscription calendar' })
    ).toBeTruthy();
    expect(
      getByRole('checkbox', { name: 'Team feed Subscription calendar' })
    ).toBeTruthy();
    expect(getByRole('checkbox', { name: 'Calendar' })).toBeTruthy();
  });

  it('still changes whether a subscription calendar makes you busy', () => {
    const { getByText } = openBusyCalendars();
    fireEvent.click(getByText('Holidays'));
    expect(state.mutate).toHaveBeenCalledWith(
      {
        userId: 'user-1',
        calendarIds: ['own-holidays'],
        contributesToAvailability: false,
      },
      expect.anything()
    );
  });
});

describe('MobileCalendarSettingsPage choices and time', () => {
  it('chooses an inline week start without opening a native select', () => {
    const { getByRole, queryByRole } = render(() => (
      <MobileCalendarSettingsPage onBack={() => {}} />
    ));
    fireEvent.click(getByRole('button', { name: 'Week starts on' }));
    fireEvent.click(getByRole('button', { name: 'Monday' }));
    expect(state.weekStartsOn).toHaveBeenCalledWith(1);
    expect(queryByRole('combobox', { name: 'Week starts on' })).toBeNull();
  });

  it('keeps Sunday mapped to the persisted zero value', () => {
    const { getByRole } = render(() => (
      <MobileCalendarSettingsPage onBack={() => {}} />
    ));
    fireEvent.click(getByRole('button', { name: 'Week starts on' }));
    fireEvent.click(getByRole('button', { name: 'Sunday' }));
    expect(state.weekStartsOn).toHaveBeenCalledWith(0);
  });

  it('commits bounded phone clock values and replaces the active inline field', () => {
    const { getByRole, queryByRole } = render(() => (
      <MobileCalendarSettingsPage onBack={() => {}} />
    ));
    const start = getByRole('button', { name: 'Start time' });
    fireEvent.click(start);
    fireEvent.keyDown(getByRole('spinbutton', { name: 'Hour' }), {
      key: 'Home',
    });
    expect(state.startTime).toHaveBeenCalledWith('06:00');
    expect(start.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(getByRole('button', { name: 'Week starts on' }));
    expect(start.getAttribute('aria-expanded')).toBe('false');
    expect(queryByRole('spinbutton', { name: 'Hour' })).toBeNull();
  });

  it('replaces short inline choices and commits the selected clock format', () => {
    const { getByRole, queryByRole } = render(() => (
      <MobileCalendarSettingsPage onBack={() => {}} />
    ));
    fireEvent.click(getByRole('button', { name: 'Week starts on' }));
    const format = getByRole('button', { name: 'Time format' });
    fireEvent.click(format);
    expect(queryByRole('button', { name: 'Monday' })).toBeNull();
    fireEvent.click(getByRole('button', { name: '24-hour' }));
    expect(state.timeFormat).toHaveBeenCalledWith('24-hour');
    expect(format.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(format);
  });

  it('commits teammate sharing from the same inline choice parts', () => {
    state.sharingEnabled = true;
    const { getByRole, queryByRole } = render(() => (
      <MobileCalendarSettingsPage onBack={() => {}} />
    ));
    const trigger = getByRole('button', { name: 'Share with teammates' });
    fireEvent.click(trigger);
    fireEvent.click(getByRole('button', { name: /^Nothing/ }));
    expect(state.sharing).toHaveBeenCalledWith('none');
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    expect(queryByRole('dialog')).toBeNull();
  });
});

import { useCalendarPreferences } from '@app/features/calendar/utils/preferences';
import type { VisibleCalendar } from '@queries/calendar/calendars';
import type { CreateCalendarEvent } from '@service-cognition/generated/tools/types';
import type { Link } from '@service-email/generated/schemas';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { For, type JSX, Show } from 'solid-js';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';

const mocks = vi.hoisted(() => ({
  calendars: [] as VisibleCalendar[],
  links: [] as Link[],
  calendarError: false,
  linksError: false,
  firstSync: false,
  refetchCalendars: vi.fn(),
  refetchLinks: vi.fn(),
  startAddInbox: vi.fn(),
  execute: vi.fn(),
  guestInvites: (): boolean => true,
  touch: false,
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock(
  '@app/features/calendar/views/composer/mobile/MobileAgentComposer',
  () => ({
    MobileAgentComposer: (props: {
      model: { submit: () => void; setTimeZone: (zone: string) => void };
      children: JSX.Element;
    }) => (
      <div data-testid="phone-agent-draft">
        {props.children}
        <button onClick={props.model.submit}>Create event</button>
        <button onClick={() => props.model.setTimeZone('America/New_York')}>
          Select zone
        </button>
      </div>
    ),
  })
);
vi.mock('@components/app/split-layout/split-router/mention-links', () => ({
  useMacroMentionLinkResolver: () => () => undefined,
}));
vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarGuestInvitesFlag: () => () => mocks.guestInvites(),
  useCalendarTimeZoneSettingFlagState: () => () => ({
    enabled: false,
    loading: false,
  }),
}));
vi.mock('@queries/calendar/calendars', () => ({
  useVisibleCalendarsQuery: () => ({
    isSuccess: !mocks.calendarError,
    isError: mocks.calendarError,
    data: mocks.calendars,
    refetch: mocks.refetchCalendars,
  }),
}));
vi.mock('@queries/calendar/first-sync', () => ({
  useCalendarFirstSync: () => () => mocks.firstSync,
}));
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => ({
    isSuccess: !mocks.linksError,
    isError: mocks.linksError,
    data: { links: mocks.links },
    refetch: mocks.refetchLinks,
  }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'macro|self' }));
vi.mock('@core/email-link', () => ({
  useAddInboxFlow: () => mocks.startAddInbox,
}));
vi.mock('@core/user', () => ({
  recipientEntityMapper: () => (value: unknown) => value,
}));
vi.mock('@ui', async () => {
  const { cn } = await import('@app/components/ui/utils/classname');
  return {
    cn,
    Layer: (props: { children: JSX.Element }) => props.children,
    Button: (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
      <button {...props} />
    ),
  };
});
vi.mock('./EventPreview', () => ({
  CalendarToolEventPreview: (props: {
    timeZone?: string;
    validationError?: () => string | undefined;
    submission?: () =>
      | { time: { kind: string; startsAt?: string } }
      | undefined;
  }) => (
    <>
      <output aria-label="Preview zone">{props.timeZone}</output>
      <output aria-label="Preview validation">
        {props.validationError?.()}
      </output>
      <output aria-label="Preview start">
        {props.submission?.()?.time.startsAt}
      </output>
    </>
  ),
}));
vi.mock('@app/features/calendar/views/composer/AgentComposer', async () => {
  const { useCalendarComposer } = await import(
    '@app/features/calendar/context/calendar-composer-context'
  );
  return {
    AgentComposer: () => {
      const model = useCalendarComposer();
      const controller = model.controller;
      return (
        <>
          <Show when={model.showsCalendarChoice()}>
            <select
              aria-label="Calendar"
              value={controller.effectiveCalendarId() ?? ''}
              onChange={(event) =>
                controller.setField('calendarId', event.currentTarget.value)
              }
            >
              <option value="">Choose calendar</option>
              <For each={controller.calendarOptions()}>
                {(option) => <option value={option.id}>{option.label}</option>}
              </For>
            </select>
          </Show>
          <output aria-label="Time format">{model.range.timeFormat}</output>
          <output aria-label="Conference">
            {controller.state().conference}
          </output>
          <button
            type="button"
            onClick={() => controller.setField('conference', 'macro')}
          >
            Pick Macro call
          </button>
          <button
            disabled={!model.canSave() || model.formIsDisabled()}
            onClick={model.submit}
          >
            Create event
          </button>
        </>
      );
    },
  };
});

import {
  CalendarDraftComposer,
  type CalendarDraftComposerProps,
} from './DraftComposer';

const link = (id: string, overrides: Partial<Link> = {}): Link =>
  ({
    id,
    macro_id: 'macro|self',
    email_address: `${id}@example.com`,
    is_primary: id === 'work',
    needs_reauth: false,
    needs_calendar_permission: false,
    calendar_disabled: false,
    ...overrides,
  }) as Link;
const calendar = (id: string): VisibleCalendar => ({
  id: `${id}-calendar`,
  emailLinkId: id,
  emailAddress: `${id}@example.com`,
  name: id,
  isPrimary: true,
  isWritable: true,
  isSubscription: false,
  provider: 'google',
  capabilities: {
    autoDecline: true,
    emailReminders: true,
    customRecurrence: false,
    removeConference: false,
    resetRsvp: false,
    guestPolicy: true,
  },
  defaultReminders: [],
});

function showDraft(
  calendarId?: string,
  overrides: Partial<CreateCalendarEvent> = {},
  registerSubmitReader?: CalendarDraftComposerProps['registerSubmitReader'],
  showPreview = false
) {
  const draft = {
    title: 'Customer demo',
    calendarId,
    time: {
      kind: 'timed',
      startsAt: '2030-01-01T12:00:00Z',
      endsAt: '2030-01-01T13:00:00Z',
    },
    ...overrides,
  } as CreateCalendarEvent;
  // The account's zone setting is off, so the draft keeps time in the device's.
  return render(() => (
    <QueryClientProvider client={new QueryClient()}>
      <CalendarDraftComposer
        initialData={draft}
        previewKey="test"
        registerSubmitReader={registerSubmitReader}
        showPreview={showPreview}
        sink={{
          canAct: () => true,
          lockedNotice: () => undefined,
          onExecute: mocks.execute,
          onReject: async () => true,
        }}
      />
    </QueryClientProvider>
  ));
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.execute.mockResolvedValue(true);
  mocks.startAddInbox.mockResolvedValue(undefined);
  mocks.guestInvites = () => true;
  mocks.touch = false;
  mocks.calendarError = false;
  mocks.linksError = false;
  mocks.firstSync = false;
  mocks.links = [link('personal'), link('work')];
  mocks.calendars = [calendar('personal'), calendar('work')];
});
afterEach(cleanup);

it('routes phone drafts through the shared agent model without mounting the desktop form', async () => {
  mocks.touch = true;
  showDraft();
  expect(screen.getByTestId('phone-agent-draft')).not.toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: 'Create event' }));
  expect(mocks.execute).toHaveBeenCalledWith(
    expect.objectContaining({
      title: 'Customer demo',
      calendarId: 'work-calendar',
    })
  );
});

it('previews the same explicit time zone and instant that a review submits', async () => {
  mocks.touch = true;
  let read: (() => Promise<CreateCalendarEvent | undefined>) | undefined;
  showDraft(
    undefined,
    {
      time: {
        kind: 'timed',
        startsAt: '2030-01-01T12:00:00Z',
        endsAt: '2030-01-01T13:00:00Z',
        timeZone: 'UTC',
      },
    },
    (reader) => {
      read = reader;
    },
    true
  );
  fireEvent.click(screen.getByRole('button', { name: 'Select zone' }));
  const submitted = await read?.();
  expect(submitted?.time).toMatchObject({
    kind: 'timed',
    timeZone: 'America/New_York',
  });
  expect(screen.getByLabelText('Preview zone').textContent).toBe(
    'America/New_York'
  );
  if (submitted?.time.kind === 'timed') {
    expect(screen.getByLabelText('Preview start').textContent).toBe(
      submitted.time.startsAt
    );
  }
});

it.each([
  ['', '2030-01-01T13:00:00Z', 'Enter a start date.'],
  ['2030-01-01T12:00:00Z', '', 'Enter an end date.'],
])('reports an incomplete range (%s, %s)', (startsAt, endsAt, message) => {
  mocks.touch = true;
  showDraft(
    undefined,
    { time: { kind: 'timed', startsAt, endsAt } },
    undefined,
    true
  );
  expect(screen.getByLabelText('Preview validation').textContent).toBe(message);
});

it('reports the selected-zone DST gap rather than an end-time error', () => {
  mocks.touch = true;
  showDraft(
    undefined,
    {
      time: {
        kind: 'timed',
        startsAt: '2030-03-10T02:30:00Z',
        endsAt: '2030-03-10T03:30:00Z',
        timeZone: 'UTC',
      },
    },
    undefined,
    true
  );
  fireEvent.click(screen.getByRole('button', { name: 'Select zone' }));
  expect(screen.getByLabelText('Preview validation').textContent).toBe(
    'These times do not form a valid range in the selected time zone.'
  );
});

it('reports the blocking draft field to the preview without changing review actions', () => {
  mocks.touch = true;
  showDraft(undefined, { title: '' }, undefined, true);
  expect(screen.getByLabelText('Preview validation').textContent).toContain(
    'title'
  );
  cleanup();
  showDraft(
    undefined,
    {
      time: {
        kind: 'timed',
        startsAt: '2030-01-01T13:00:00Z',
        endsAt: '2030-01-01T12:00:00Z',
      },
    },
    undefined,
    true
  );
  expect(screen.getByLabelText('Preview validation').textContent).toContain(
    'End time'
  );
  cleanup();
  showDraft(
    undefined,
    {
      time: {
        kind: 'timed',
        startsAt: 'invalid',
        endsAt: '2030-01-01T12:00:00Z',
      },
    },
    undefined,
    true
  );
  expect(screen.getByLabelText('Preview validation').textContent).toContain(
    'start date'
  );
  cleanup();
  showDraft(
    undefined,
    {
      time: { kind: 'allDay', startDate: '2030-01-03', endDate: '2030-01-01' },
    },
    undefined,
    true
  );
  expect(screen.getByLabelText('Preview validation').textContent).toContain(
    'End date'
  );
  expect(mocks.execute).not.toHaveBeenCalled();
});
describe('AI calendar draft account selection', () => {
  it.each([
    { calendarError: true, linksError: false },
    { calendarError: false, linksError: true },
    { calendarError: true, linksError: true },
  ])(
    'offers retry instead of consent for failed queries: %j',
    async (errors) => {
      Object.assign(mocks, errors);
      showDraft();
      expect(screen.getByText('Could not load your calendars.')).not.toBeNull();
      expect(screen.queryByText(/Wait for it to sync/)).toBeNull();
      expect(
        screen.queryByRole('button', {
          name: /Connect calendar|Reconnect calendar/,
        })
      ).toBeNull();
      expect(
        screen.getByRole('button', { name: 'Create event' })
      ).toHaveProperty('disabled', true);
      await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
      expect(mocks.refetchCalendars).toHaveBeenCalledTimes(
        Number(errors.calendarError)
      );
      expect(mocks.refetchLinks).toHaveBeenCalledTimes(
        Number(errors.linksError)
      );
      expect(mocks.startAddInbox).not.toHaveBeenCalled();
    }
  );

  it('defaults to the primary inbox even when a personal calendar is listed first', async () => {
    showDraft();
    await fireEvent.click(screen.getByRole('button', { name: 'Create event' }));
    expect(mocks.execute).toHaveBeenCalledWith(
      expect.objectContaining({ calendarId: 'work-calendar' })
    );
  });

  it('requires a choice while the primary calendar is backfilling', async () => {
    mocks.calendars = [calendar('personal')];
    showDraft();
    const submit = screen.getByRole('button', { name: 'Create event' });
    expect(submit).toHaveProperty('disabled', true);
    expect(screen.getByText(/Wait for it to sync/)).not.toBeNull();
    await fireEvent.change(screen.getByRole('combobox'), {
      target: { value: 'personal-calendar' },
    });
    expect(submit).toHaveProperty('disabled', false);
    await fireEvent.click(submit);
    expect(mocks.execute).toHaveBeenCalledWith(
      expect.objectContaining({ calendarId: 'personal-calendar' })
    );
  });

  it('rejects a cached writable calendar whose Google grant expired and reconnects the right account', async () => {
    mocks.links = [
      link('personal'),
      link('work', { needs_reauth: true, provider: 'GMAIL' }),
    ];
    showDraft('work-calendar');
    expect(screen.getByRole('button', { name: 'Create event' })).toHaveProperty(
      'disabled',
      true
    );
    expect(screen.queryByRole('option', { name: 'work' })).toBeNull();
    expect(
      screen.getByText(
        'The requested calendar is unavailable. Reconnect it or choose another calendar.'
      )
    ).not.toBeNull();
    await fireEvent.click(
      screen.getByRole('button', { name: 'Reconnect calendar' })
    );
    expect(mocks.startAddInbox).toHaveBeenCalledExactlyOnceWith({
      scopes: 'gmail_and_calendar',
      provider: 'GMAIL',
      reconnectLinkId: 'work',
      emailAddress: 'work@example.com',
      purpose: 'calendar',
    });
    expect(mocks.execute).not.toHaveBeenCalled();
  });

  it('does not replace a deleted requested calendar with the primary calendar', () => {
    showDraft('deleted-calendar');
    expect(screen.getByRole('button', { name: 'Create event' })).toHaveProperty(
      'disabled',
      true
    );
    expect(
      screen.getByText(/requested calendar is unavailable/)
    ).not.toBeNull();
    expect(
      screen.getByRole('button', { name: 'Connect calendar' })
    ).not.toBeNull();
  });

  it.each([
    { case: 'no inbox', links: [] as Link[] },
    {
      case: 'an inbox without calendar access',
      links: [link('work', { needs_calendar_permission: true })],
    },
  ])(
    'asks to connect a calendar rather than wait for one with $case',
    (fixture) => {
      mocks.links = fixture.links;
      mocks.calendars = [];
      showDraft('deleted-calendar', {}, undefined, true);
      expect(
        screen.getByText('Connect a calendar to create this event.')
      ).not.toBeNull();
      expect(screen.queryByText(/Wait for it to sync/)).toBeNull();
      expect(
        screen.getByRole('button', { name: 'Connect calendar' })
      ).not.toBeNull();
      expect(screen.queryByRole('combobox', { name: 'Calendar' })).toBeNull();
      expect(screen.getByLabelText('Preview validation').textContent).toBe('');
    }
  );

  it('asks to wait while a connected inbox discovers its first calendars', () => {
    mocks.links = [link('work')];
    mocks.calendars = [];
    mocks.firstSync = true;
    showDraft('work-calendar');
    expect(
      screen.getByText(
        'The requested calendar is unavailable. Wait for it to sync.'
      )
    ).not.toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Calendar' })).toBeNull();
    expect(
      screen.queryByText('Connect a calendar to create this event.')
    ).toBeNull();
  });

  it('asks to reconnect the requested inbox even with no calendar to write to', () => {
    mocks.links = [link('work', { needs_calendar_permission: true })];
    mocks.calendars = [];
    showDraft();
    expect(
      screen.getByText('The requested calendar is unavailable. Reconnect it.')
    ).not.toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Calendar' })).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Reconnect calendar' })
    ).not.toBeNull();
    expect(
      screen.queryByText('Connect a calendar to create this event.')
    ).toBeNull();
  });

  // Connect calendar asks as Booking links does: an own inbox without
  // working calendar access first, another account only without one.
  it.each([
    {
      primaryExpired: false,
      consent: { scopes: 'gmail_and_calendar', purpose: 'calendar' },
    },
    {
      primaryExpired: true,
      consent: {
        scopes: 'gmail_and_calendar',
        provider: undefined,
        reconnectLinkId: 'work',
        emailAddress: 'work@example.com',
        purpose: 'calendar',
      },
    },
  ])(
    'connects a calendar for a removed calendar account (primary expired: $primaryExpired)',
    async ({ primaryExpired, consent }) => {
      mocks.links = [link('work', { needs_reauth: primaryExpired })];
      showDraft('personal-calendar');
      expect(
        screen.getByRole('button', { name: 'Create event' })
      ).toHaveProperty('disabled', true);
      expect(
        screen.queryByRole('button', { name: 'Reconnect calendar' })
      ).toBeNull();
      await fireEvent.click(
        screen.getByRole('button', { name: 'Connect calendar' })
      );
      expect(mocks.startAddInbox).toHaveBeenCalledExactlyOnceWith(consent);
    }
  );
});

describe('AI calendar draft Macro calls', () => {
  it('opens on the conferencing the agent drafted', () => {
    showDraft(undefined, { addMacroCall: true });
    expect(screen.getByLabelText('Conference').textContent).toBe('macro');
  });

  it('executes the tool with addMacroCall when the user picks a Macro call', async () => {
    showDraft(undefined, {
      attendees: [{ email: 'guest@example.com' }],
      addConference: false,
    });
    expect(screen.getByLabelText('Conference').textContent).toBe('none');
    await fireEvent.click(
      screen.getByRole('button', { name: 'Pick Macro call' })
    );
    expect(screen.getByLabelText('Conference').textContent).toBe('macro');
    await fireEvent.click(screen.getByRole('button', { name: 'Create event' }));
    expect(mocks.execute).toHaveBeenCalledWith(
      expect.objectContaining({
        addMacroCall: true,
        addConference: false,
        attendees: [{ email: 'guest@example.com' }],
      })
    );
  });
});

describe('AI calendar draft guest permissions', () => {
  const agentPolicy = {
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: true,
  };

  it('creates the event with the guest permissions the agent drafted', async () => {
    showDraft(undefined, { guestPolicy: agentPolicy });
    await fireEvent.click(screen.getByRole('button', { name: 'Create event' }));
    expect(mocks.execute).toHaveBeenCalledWith(
      expect.objectContaining({ guestPolicy: agentPolicy })
    );
  });

  it('leaves the drafted guest permissions out while the rollout is off', async () => {
    mocks.guestInvites = () => false;
    showDraft(undefined, { guestPolicy: agentPolicy });
    await fireEvent.click(screen.getByRole('button', { name: 'Create event' }));
    expect(mocks.execute).toHaveBeenCalledOnce();
    expect(mocks.execute.mock.calls[0][0].guestPolicy).toBeUndefined();
  });
});

describe('AI calendar draft time format', () => {
  it('shows the times on the calendar’s clock', () => {
    const [, setPreferences] = useCalendarPreferences();
    setPreferences('timeFormat', '24-hour');
    onTestFinished(() => setPreferences('timeFormat', '12-hour'));
    showDraft();
    expect(screen.getByLabelText('Time format').textContent).toBe('24-hour');
  });
});

describe('calendar batch preparation', () => {
  it('captures the same validated snapshot without creating an event', async () => {
    let read: (() => Promise<CreateCalendarEvent | undefined>) | undefined;
    showDraft(undefined, {}, (reader) => {
      read = reader;
    });
    expect(read).toBeDefined();
    expect(await read?.()).toMatchObject({
      title: 'Customer demo',
      time: { kind: 'timed' },
    });
    expect(mocks.execute).not.toHaveBeenCalled();
  });
  it('cannot prepare an event on an unavailable calendar', async () => {
    let read: (() => Promise<CreateCalendarEvent | undefined>) | undefined;
    showDraft('deleted-calendar', {}, (reader) => {
      read = reader;
    });
    expect(read).toBeDefined();
    expect(await read?.()).toBeUndefined();
    expect(mocks.execute).not.toHaveBeenCalled();
  });
});

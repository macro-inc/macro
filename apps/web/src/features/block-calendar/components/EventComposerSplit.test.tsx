// @vitest-environment jsdom
import 'fake-indexeddb/auto';
import type { EventEditorInitialValues } from '@app/features/calendar/components/composer/event-form-model';
import type { CalendarEvent } from '@app/features/calendar/types';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope, setPressedKeys } from '@core/hotkey/state';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EventComposerSplit } from './EventComposerSplit';

const mocks = vi.hoisted(() => ({
  canForward: false,
  controllerEnabled: undefined as (() => boolean) | undefined,
  close: vi.fn(),
  save: vi.fn((..._args: unknown[]) => Promise.resolve()),
  personalZone: undefined as
    | {
        setZone: (zone: string | undefined) => void;
        setKnown: (known: boolean) => void;
      }
    | undefined,
}));
vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarGuestInvitesFlag: () => () => false,
  useCalendarInvitationForwardFlag: () => () => true,
  useCalendarTimeZoneSettingFlag: () => () => false,
}));
vi.mock('@app/features/calendar-time-zone/calendar-time-zone', async () => {
  const { createSignal } = await import('solid-js');
  const [zone, setZone] = createSignal<string>();
  const [known, setKnown] = createSignal(true);
  mocks.personalZone = { setZone, setKnown };
  const timeZone = () =>
    zone() ?? Intl.DateTimeFormat().resolvedOptions().timeZone;
  return {
    useDefaultTimeZone: () => timeZone,
    useDefaultTimeZoneState: () => ({ timeZone, known }),
  };
});
vi.mock('@app/features/calendar/hooks/create-guest-invite-controller', () => ({
  createGuestInviteController: (
    _event: unknown,
    _enabled: () => boolean,
    forwardEnabled: () => boolean
  ) => {
    mocks.controllerEnabled = forwardEnabled;
    return { canForward: () => mocks.canForward };
  },
}));
vi.mock('@app/features/calendar-view/components/EventGuests', () => ({
  EventForwardInvitationAction: () => (
    <button type="button">Forward invitation</button>
  ),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: { close: mocks.close, setDisplayName: vi.fn() },
    panelRef: () => null,
  }),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@queries/calendar/first-sync', () => ({
  useCalendarFirstSync: () => () => false,
}));
vi.mock('@app/features/calendar/hooks/use-synced-calendar-event', () => ({
  useSyncedCalendarEvent: () => () => undefined,
}));
vi.mock('@app/features/calendar/hooks/use-event-editor', () => ({
  useEventEditor: () => ({
    initialValues: () => undefined,
    save: mocks.save,
    calendarOptions: () => [],
    guestOptions: () => [],
    pending: () => false,
    saveError: () => undefined,
    disabledFields: () => ({}),
    addOnlyGuests: () => false,
    guestsReadOnlyReason: () => undefined,
    guestListHidden: () => false,
    guestPolicyEditable: () => false,
    detailsReadOnlyReason: () => undefined,
    showRecurringEditNotice: () => false,
    replacementRequest: () => undefined,
  }),
}));
vi.mock('@app/features/calendar/views/event-replacement', () => ({
  useEventReplacement: () => ({ start: vi.fn() }),
  EventReplacement: () => null,
}));
vi.mock(
  '@app/features/calendar/views/composer/CalendarDesktopPlacement',
  async () => {
    const { useCalendarComposer } = await import(
      '@app/features/calendar/context/calendar-composer-context'
    );
    return {
      CalendarDesktopPlacement: (props: {
        children?: JSX.Element;
        footerLeading?: JSX.Element;
        onClose: () => void;
      }) => {
        const composer = useCalendarComposer();
        const controller = composer.controller;
        return (
          <>
            {props.children}
            <output aria-label="Time zone">{composer.timeZone()}</output>
            <output aria-label="Changed">{String(composer.isDirty())}</output>
            <button
              type="button"
              onClick={() => controller.setField('start', '2030-01-07T10:30')}
            >
              Move start
            </button>
            <button
              type="button"
              onClick={() => composer.setTimeZone('Europe/Paris')}
            >
              Use Paris time
            </button>
            <button
              type="button"
              onClick={() => {
                controller.changeRecurrenceChoice('custom');
                controller.setCustomConfig((config) => ({
                  ...config,
                  ends: { kind: 'on', date: '2030-01-20' },
                }));
              }}
            >
              Repeat until January 20
            </button>
            <button type="button" onClick={composer.submit}>
              Save
            </button>
            <button
              type="button"
              onClick={() => {
                controller.setRange('2030-03-31T00:30', '2030-03-31T03:00');
                composer.when.chooseWheelTime('start', '04:00');
              }}
            >
              Wheel the start to 4:00
            </button>
            <button
              type="button"
              onClick={() => {
                controller.setRange('2030-03-31T00:55', '2030-03-31T01:00');
                composer.when.chooseWheelTime('end', '01:30');
              }}
            >
              Wheel the end to 1:30
            </button>
            <output aria-label="End">{controller.state().end}</output>
            <button type="button" onClick={() => composer.when.open('when')}>
              Open the date picker
            </button>
            <button type="button" onClick={() => composer.when.close()}>
              Close the date picker
            </button>
            <footer>{props.footerLeading}</footer>
            <button type="button" onClick={props.onClose}>
              Cancel
            </button>
            <output aria-label="Conference">
              {controller.state().conference}
            </output>
            <output aria-label="Start">{controller.state().start}</output>
            <output aria-label="Location">{controller.state().location}</output>
            <input
              aria-label="Title"
              value={controller.state().title}
              onInput={(event) =>
                controller.setField('title', event.currentTarget.value)
              }
            />
          </>
        );
      },
    };
  }
);
afterEach(() => {
  cleanup();
  setActiveScope('global');
  setPressedKeys(new Set<string>());
  mocks.close.mockClear();
  mocks.save.mockClear();
});

it('defaults a new event to a Macro call', () => {
  render(() => <EventComposerSplit />);
  expect(screen.getByLabelText('Conference').textContent).toBe('macro');
});

const GUEST_COPY = {
  calendar: { id: 'calendar-1', name: 'Calendar', color: 'orange' },
  isCancelled: false,
} as CalendarEvent;

it('offers Forward invitation in the footer of an event the viewer cannot invite to', () => {
  mocks.canForward = true;
  render(() => <EventComposerSplit event={GUEST_COPY} />);
  expect(
    screen.getByRole('button', { name: 'Forward invitation' }).closest('footer')
  ).not.toBeNull();
  // The forward follows its own flag.
  expect(mocks.controllerEnabled?.()).toBe(true);
});

it('offers no forward while composing a new event', () => {
  mocks.canForward = true;
  render(() => <EventComposerSplit />);
  expect(
    screen.queryByRole('button', { name: 'Forward invitation' })
  ).toBeNull();
});

it('offers no forward when the viewer may not forward', () => {
  mocks.canForward = false;
  render(() => <EventComposerSplit event={GUEST_COPY} />);
  expect(
    screen.queryByRole('button', { name: 'Forward invitation' })
  ).toBeNull();
});

const OPENED: EventEditorInitialValues = {
  title: 'Planning',
  allDay: false,
  start: '2030-01-07T10:00',
  end: '2030-01-07T11:00',
  recurrenceLines: [],
  guests: 'alice@example.com',
  location: '',
  description: '',
  conference: 'none',
};

function suggestion() {
  let resolve!: (values: Partial<EventEditorInitialValues>) => void;
  const pending = new Promise<Partial<EventEditorInitialValues>>((settle) => {
    resolve = settle;
  });
  return { pending, resolve };
}

it('fills an untouched new event with values suggested after it opened', async () => {
  const { pending, resolve } = suggestion();
  render(() => (
    <EventComposerSplit initialValues={OPENED} suggestedValues={pending} />
  ));
  expect(
    screen.getByText('Reading the email for a time and place')
  ).toBeTruthy();

  resolve({
    title: 'Q1 planning',
    start: '2030-01-08T14:00',
    end: '2030-01-08T15:00',
    location: 'Room 4',
  });

  await waitFor(() =>
    expect(screen.getByLabelText('Location').textContent).toBe('Room 4')
  );
  expect((screen.getByRole('textbox') as HTMLInputElement).value).toBe(
    'Q1 planning'
  );
  expect(screen.getByLabelText('Start').textContent).toBe('2030-01-08T14:00');
  expect(
    screen.queryByText('Reading the email for a time and place')
  ).toBeNull();
});

it('keeps what the user changed before suggestions arrived', async () => {
  const { pending, resolve } = suggestion();
  render(() => (
    <EventComposerSplit initialValues={OPENED} suggestedValues={pending} />
  ));
  fireEvent.input(screen.getByRole('textbox'), {
    target: { value: 'My title' },
  });

  resolve({ title: 'Q1 planning', location: 'Room 4' });

  await waitFor(() =>
    expect(
      screen.queryByText('Reading the email for a time and place')
    ).toBeNull()
  );
  expect((screen.getByRole('textbox') as HTMLInputElement).value).toBe(
    'My title'
  );
  expect(screen.getByLabelText('Location').textContent).toBe('');
});

describe("a new event's zone, known only after it opened", () => {
  const systemTimeZone = process.env.TZ;
  const zoneArrives = (zone: string | undefined) => {
    mocks.personalZone?.setZone(zone);
    mocks.personalZone?.setKnown(true);
  };
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

  beforeEach(() => {
    process.env.TZ = 'Europe/London';
    mocks.personalZone?.setKnown(false);
  });

  afterEach(() => {
    process.env.TZ = systemTimeZone;
    mocks.personalZone?.setZone(undefined);
    mocks.personalZone?.setKnown(true);
  });

  it("moves an untouched draft to the person's zone, at the same moments", async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    expect(screen.getByLabelText('Time zone').textContent).toBe(
      'Europe/London'
    );

    zoneArrives('Asia/Tokyo');

    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe('Asia/Tokyo')
    );
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T19:00');
    // Closing it still asks nothing: the person changed nothing.
    expect(screen.getByLabelText('Changed').textContent).toBe('false');
  });

  it('keeps times the person changed before the zone arrived', async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    fireEvent.click(screen.getByRole('button', { name: 'Move start' }));

    zoneArrives('Asia/Tokyo');
    await settle();

    expect(screen.getByLabelText('Time zone').textContent).toBe(
      'Europe/London'
    );
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T10:30');
  });

  it('keeps a zone the person picked before the zone arrived', async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    fireEvent.click(screen.getByRole('button', { name: 'Use Paris time' }));

    zoneArrives('Asia/Tokyo');
    await settle();

    expect(screen.getByLabelText('Time zone').textContent).toBe('Europe/Paris');
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T10:00');
  });

  it('waits for an open picker to close before moving the draft', async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    fireEvent.click(
      screen.getByRole('button', { name: 'Open the date picker' })
    );

    zoneArrives('Asia/Tokyo');
    await settle();
    expect(screen.getByLabelText('Time zone').textContent).toBe(
      'Europe/London'
    );

    fireEvent.click(
      screen.getByRole('button', { name: 'Close the date picker' })
    );
    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe('Asia/Tokyo')
    );
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T19:00');
  });

  it('moves a suggestion that came first to the zone that came after', async () => {
    const { pending, resolve } = suggestion();
    render(() => (
      <EventComposerSplit initialValues={OPENED} suggestedValues={pending} />
    ));
    resolve({ start: '2030-01-08T14:00', end: '2030-01-08T15:00' });
    await waitFor(() =>
      expect(screen.getByLabelText('Start').textContent).toBe(
        '2030-01-08T14:00'
      )
    );

    zoneArrives('Asia/Tokyo');

    await waitFor(() =>
      expect(screen.getByLabelText('Start').textContent).toBe(
        '2030-01-08T23:00'
      )
    );
    expect(screen.getByLabelText('Time zone').textContent).toBe('Asia/Tokyo');
  });

  it('puts a suggestion that comes after the zone in that zone', async () => {
    const { pending, resolve } = suggestion();
    render(() => (
      <EventComposerSplit initialValues={OPENED} suggestedValues={pending} />
    ));
    zoneArrives('Asia/Tokyo');
    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe('Asia/Tokyo')
    );

    resolve({ start: '2030-01-08T14:00', end: '2030-01-08T15:00' });

    await waitFor(() =>
      expect(screen.getByLabelText('Start').textContent).toBe(
        '2030-01-08T23:00'
      )
    );
    expect(screen.getByLabelText('Time zone').textContent).toBe('Asia/Tokyo');
  });

  // Class web-cal-rule-zone: when this fails, a repeating event drafted in
  // the person's zone on a device in another one stops repeating on the end
  // date as the device reads it, a day early or late.
  it("ends a custom repeat at the end of its last day in the person's zone", async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    zoneArrives('America/New_York');
    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe(
        'America/New_York'
      )
    );

    fireEvent.click(
      screen.getByRole('button', { name: 'Repeat until January 20' })
    );
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(mocks.save).toHaveBeenCalledTimes(1);
    const [values] = mocks.save.mock.calls[0] ?? [];
    // 23:59:59 on January 20 in New York, not in London.
    expect((values as EventEditorInitialValues).recurrenceLines?.[0]).toContain(
      'UNTIL=20300121T045959Z'
    );
  });

  // Class web-cal-range-zone: when this fails, turning the start wheel of
  // an event in the person's zone keeps its length on the device's clock.
  it("keeps the length in the person's zone when a wheel moves the start", async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    zoneArrives('America/New_York');
    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe(
        'America/New_York'
      )
    );

    // 00:30–03:00 is 2.5 hours in New York, 90 minutes on London's clock.
    fireEvent.click(
      screen.getByRole('button', { name: 'Wheel the start to 4:00' })
    );

    expect(screen.getByLabelText('Start').textContent).toBe('2030-03-31T04:00');
    expect(screen.getByLabelText('End').textContent).toBe('2030-03-31T06:30');
  });

  it("measures the end wheel's shortest event in the person's zone", async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);
    zoneArrives('America/New_York');
    await waitFor(() =>
      expect(screen.getByLabelText('Time zone').textContent).toBe(
        'America/New_York'
      )
    );

    // Five minutes after 00:55 is 01:00 in New York; London skips to 02:00.
    fireEvent.click(
      screen.getByRole('button', { name: 'Wheel the end to 1:30' })
    );

    expect(screen.getByLabelText('End').textContent).toBe('2030-03-31T01:30');
  });

  it("stays in the device's zone when the person's zone could not be read", async () => {
    render(() => <EventComposerSplit initialValues={OPENED} />);

    zoneArrives(undefined);
    await settle();

    expect(screen.getByLabelText('Time zone').textContent).toBe(
      'Europe/London'
    );
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T10:00');
  });

  it('never moves an existing event being edited', async () => {
    render(() => (
      <EventComposerSplit event={GUEST_COPY} initialValues={OPENED} />
    ));

    zoneArrives('Asia/Tokyo');
    await settle();

    expect(screen.getByLabelText('Time zone').textContent).toBe(
      'Europe/London'
    );
    expect(screen.getByLabelText('Start').textContent).toBe('2030-01-07T10:00');
  });
});

it('closes on cancel without calling the save callback', () => {
  const onSaveSuccess = vi.fn();
  render(() => <EventComposerSplit onSaveSuccess={onSaveSuccess} />);
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(mocks.close).toHaveBeenCalledTimes(1);
  expect(onSaveSuccess).not.toHaveBeenCalled();
});

// The composer opens in a popover split, under the app's global hotkeys. A
// global shortcut such as Ctrl+; (toggle settings) must still run from its
// fields and claim the key, or WebKitGTK's own Ctrl+; opens its emoji picker.
it('runs global hotkeys from its fields', () => {
  const toggleSettings = vi.fn(() => true);
  render(() => {
    useHotKeyRoot();
    const [attachPopoverScope] = useHotkeyDOMScope('popover-split');
    registerHotkey({
      hotkey: 'cmd+;',
      scopeId: 'global',
      description: 'Toggle settings',
      keyDownHandler: toggleSettings,
      runWithInputFocused: true,
    });
    return (
      <div ref={attachGlobalDOMScope}>
        <div ref={attachPopoverScope}>
          <EventComposerSplit />
        </div>
      </div>
    );
  });
  const title = screen.getByRole('textbox');
  title.focus();

  const keydown = new KeyboardEvent('keydown', {
    key: ';',
    code: 'Semicolon',
    ctrlKey: true,
    bubbles: true,
    cancelable: true,
  });
  title.dispatchEvent(keydown);

  expect(toggleSettings).toHaveBeenCalledTimes(1);
  expect(keydown.defaultPrevented).toBe(true);
});

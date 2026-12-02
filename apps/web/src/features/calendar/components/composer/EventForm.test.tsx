/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import {
  type Accessor,
  type ComponentProps,
  createSignal,
  type JSX,
} from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const calendar = vi.hoisted(() => ({ syncing: (): boolean => false }));

vi.mock('@queries/calendar/first-sync', () => ({
  useCalendarFirstSync: (enabled: Accessor<boolean>) => () =>
    enabled() && calendar.syncing(),
}));

vi.mock('../../hooks/use-calendar-ui-flag', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('../../hooks/use-calendar-ui-flag')
  >()),
  useCalendarTimeZoneSettingFlag: () => () => false,
}));
vi.mock('@components/app/split-layout/split-router/mention-links', () => ({
  useMacroMentionLinkResolver: () => () => undefined,
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/MarkdownTextarea',
  () => ({ MarkdownTextarea: () => null })
);
vi.mock('@property/editors/selectors/PropertyEntitySelector', () => ({
  PropertyEntitySelector: () => {
    const input = document.createElement('input');
    input.setAttribute('aria-label', 'Search for guests');
    return input;
  },
}));

import { createCalendarComposer } from '../../primitives/create-calendar-composer';
import { createCalendarComposerSetup } from '../../primitives/create-calendar-composer-setup';
import { MobileComposer } from '../../views/composer/mobile/MobileComposer';
import { ComposerSubmit } from './actions/ComposerSubmit';
import { createCalendarEventFormController } from './create-calendar-event-form-controller';
import { DesktopComposerFields } from './desktop/DesktopComposerFields';
import { DesktopComposerFooter } from './desktop/DesktopComposerFooter';
import { EventForm } from './EventForm';
import type { EventEditorCalendarOption } from './event-form-model';
import { ComposerConference } from './parts/ComposerConference';
import { ComposerNotices } from './parts/ComposerNotices';
import { ComposerRoot } from './parts/ComposerRoot';

class ObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const WORK_CALENDAR: EventEditorCalendarOption = {
  id: 'work-calendar',
  provider: 'google',
  capabilities: {
    autoDecline: true,
    emailReminders: true,
    customRecurrence: false,
    removeConference: false,
    resetRsvp: false,
    guestPolicy: true,
    conferenceProvider: 'google_meet',
  },
  label: 'Work',
  color: '#123456',
  defaultReminders: [],
  isPrimary: true,
};

/** Renders the form and counts the edits it reports back to its host. */
function showForm(
  props: Partial<ComponentProps<typeof EventForm>> = {},
  calendarOptions: Accessor<EventEditorCalendarOption[]> = () => [WORK_CALENDAR]
) {
  const edits = { count: 0 };
  render(() => {
    const controller = createCalendarEventFormController({
      initialValue: {
        title: 'Customer demo',
        allDay: false,
        start: '2030-01-01T12:00',
        end: '2030-01-01T13:00',
        recurrenceLines: [],
        guests: '',
        location: '',
        description: '',
        conference: 'none',
        calendarId: calendarOptions()[0]?.id,
      },
      calendarOptions,
      guestOptions: () => [],
      onChange: () => {
        edits.count += 1;
        // An edit loop overflows the stack and takes the app down with it, so
        // fail the test instead of hanging it.
        if (edits.count > 50) throw new Error('the event form never settled');
      },
    });
    return (
      <EventForm
        controller={controller}
        macroCallsEnabled
        pending={false}
        onCancel={vi.fn()}
        onSubmit={vi.fn()}
        {...props}
      />
    );
  });
  return edits;
}

beforeEach(() => {
  calendar.syncing = () => false;
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal('ResizeObserver', ObserverStub);
  vi.stubGlobal('IntersectionObserver', ObserverStub);
  vi.stubGlobal('scrollTo', vi.fn() as unknown as typeof window.scrollTo);
});

it('keeps the create draft editable until its first calendar can save it', async () => {
  const [calendars, setCalendars] = createSignal<EventEditorCalendarOption[]>(
    []
  );
  calendar.syncing = () => true;
  const onSubmit = vi.fn();
  showForm({ onSubmit }, calendars);

  expect(screen.getByRole('status').textContent).toBe('Syncing your calendar…');
  expect(screen.queryByRole('button', { name: /^Calendar$/ })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Create event' })).toBeNull();
  const title = screen.getByRole('textbox', {
    name: 'Title',
  }) as HTMLInputElement;
  fireEvent.submit(title.form!);
  expect(onSubmit).not.toHaveBeenCalled();
  await userEvent.setup().type(title, ' revised');

  setCalendars([WORK_CALENDAR]);

  expect(title.value).toBe('Customer demo revised');
  await userEvent
    .setup()
    .click(screen.getByRole('button', { name: 'Create event' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({
      title: 'Customer demo revised',
      calendarId: WORK_CALENDAR.id,
    }),
    undefined
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it('settles after a typed title instead of editing itself', async () => {
  const user = userEvent.setup();
  const edits = showForm();
  await user.type(screen.getByLabelText('Title'), 'ab');
  expect(screen.getByLabelText('Title')).toHaveProperty(
    'value',
    'Customer demoab'
  );
  expect(edits.count).toBeLessThan(10);
});

it('settles after a Macro call is picked', async () => {
  const user = userEvent.setup();
  const edits = showForm();
  const trigger = screen.getByRole('button', { name: /Video conferencing/ });
  await user.click(trigger);
  await user.click(screen.getByRole('option', { name: 'Macro call' }));
  expect(trigger.textContent).toContain('Macro call');
  expect(edits.count).toBeLessThan(10);
});

it('keeps a guest the organizer does not let modify to their own reminders', async () => {
  const user = userEvent.setup();
  showForm({
    isEdit: true,
    disabledFields: {
      calendar: true,
      title: true,
      allDay: true,
      start: true,
      end: true,
      recurrence: true,
      location: true,
      description: true,
      conference: true,
    },
    detailsReadOnlyReason: 'Only the organizer can change this event.',
  });

  await user.type(screen.getByLabelText('Title'), 'ab');
  expect(screen.getByLabelText('Title')).toHaveProperty(
    'value',
    'Customer demo'
  );
  expect(screen.getByRole('button', { name: 'Location' })).toHaveProperty(
    'disabled',
    true
  );
  expect(screen.getByLabelText('Repeats')).toHaveProperty('disabled', true);
  expect(
    screen.getByRole('button', { name: /Video conferencing/ })
  ).toHaveProperty('disabled', true);
  // Read-only on every edit, the kind and calendar no longer open their one
  // value as a list once the details are locked.
  for (const name of ['Event kind', 'Calendar']) {
    const pill = screen.getByLabelText(name);
    expect(pill).toHaveProperty('disabled', true);
    await user.click(pill);
    expect(screen.queryByRole('listbox')).toBeNull();
  }
  expect(
    screen.getByText('Only the organizer can change this event.')
  ).toBeTruthy();

  await user.click(screen.getByRole('button', { name: /Notifications/ }));
  expect(screen.getAllByRole('option').length).toBeGreaterThan(0);
});

it('lets the organizer set guest permissions, with modifying implying inviting', async () => {
  const user = userEvent.setup();
  showForm({ guestPolicyEditable: true });

  const permissions = screen.getByRole('group', { name: 'Guest permissions' });
  const modify = screen.getByRole('checkbox', { name: 'Modify event' });
  const invite = screen.getByRole('checkbox', { name: 'Invite others' });
  const seeGuests = screen.getByRole('checkbox', { name: 'See guest list' });
  expect(permissions).toBeTruthy();
  expect([
    (modify as HTMLInputElement).checked,
    (invite as HTMLInputElement).checked,
    (seeGuests as HTMLInputElement).checked,
  ]).toEqual([false, true, true]);

  await user.click(invite);
  expect((invite as HTMLInputElement).checked).toBe(false);
  await user.click(modify);
  expect((modify as HTMLInputElement).checked).toBe(true);
  expect((invite as HTMLInputElement).checked).toBe(true);
  expect((invite as HTMLInputElement).disabled).toBe(true);
});

it('offers no guest permissions without the organizer’s rights', () => {
  showForm();

  expect(screen.queryByRole('group', { name: 'Guest permissions' })).toBeNull();
});

it('describes the read-only repeat rule while an edit targets one occurrence', async () => {
  const user = userEvent.setup();
  showForm({ isEdit: true, showRecurringEditNotice: true });
  const repeats = screen.getByLabelText('Repeats');
  expect(repeats.getAttribute('aria-describedby')).toBeNull();

  await user.click(screen.getByRole('radio', { name: 'This event' }));
  expect(repeats.getAttribute('aria-readonly')).toBe('true');
  const reasonId = repeats.getAttribute('aria-describedby');
  expect(reasonId && document.getElementById(reasonId)).toBeTruthy();

  await user.click(screen.getByRole('radio', { name: 'All events' }));
  expect(repeats.getAttribute('aria-describedby')).toBeNull();
  expect(reasonId && document.getElementById(reasonId)).toBeNull();
});

it('returns guest permissions to the stored ones when an edit targets one occurrence', async () => {
  const user = userEvent.setup();
  showForm({
    isEdit: true,
    guestPolicyEditable: true,
    showRecurringEditNotice: true,
  });
  const seeGuests = screen.getByRole('checkbox', { name: 'See guest list' });

  await user.click(seeGuests);
  expect((seeGuests as HTMLInputElement).checked).toBe(false);
  await user.click(screen.getByRole('radio', { name: 'This event' }));

  expect((seeGuests as HTMLInputElement).checked).toBe(true);
  expect((seeGuests as HTMLInputElement).disabled).toBe(true);
  expect(
    screen.getByRole('group', {
      name: 'Guest permissions',
      description:
        'Guest permissions apply to all events. Choose All events to change them.',
    })
  ).toBeTruthy();

  await user.click(screen.getByRole('radio', { name: 'All events' }));
  expect((seeGuests as HTMLInputElement).disabled).toBe(false);
  expect(
    screen.queryByText(
      'Guest permissions apply to all events. Choose All events to change them.'
    )
  ).toBeNull();
});

it('moves the end with the start until the end is picked', async () => {
  const user = userEvent.setup();
  showForm();
  const start = () =>
    screen.getByRole<HTMLInputElement>('combobox', {
      name: 'event start time',
    });
  const end = () =>
    screen.getByRole<HTMLInputElement>('combobox', { name: 'event end time' });
  const typeTime = async (field: HTMLElement, time: string) => {
    await user.click(field);
    await user.keyboard(`${time}{Enter}`);
  };

  await typeTime(start(), '14:00');
  expect(start().value).toBe('2:00 PM');
  expect(end().value).toBe('3:00 PM');

  await typeTime(end(), '17:00');
  await typeTime(start(), '15:00');
  expect(end().value).toBe('5:00 PM');
  expect(
    screen.queryByText('End time must be after the start time.')
  ).toBeNull();
});

it('shows and lists times on the calendar’s 24-hour clock', async () => {
  const user = userEvent.setup();
  showForm({ timeFormat: '24-hour' });
  const start = screen.getByRole<HTMLInputElement>('combobox', {
    name: 'event start time',
  });
  const end = screen.getByRole<HTMLInputElement>('combobox', {
    name: 'event end time',
  });
  expect(start.value).toBe('12:00');
  expect(end.value).toBe('13:00');

  await user.click(start);
  expect(screen.getByRole('option', { name: /^14:00/ })).toBeTruthy();
  expect(screen.queryByRole('option', { name: /PM/ })).toBeNull();
  await user.keyboard('3p{Enter}');
  expect(start.value).toBe('15:00');
  expect(end.value).toBe('16:00');

  await user.click(end);
  expect(screen.getByRole('option', { name: /^16:15.*15min/ })).toBeTruthy();
  expect(screen.queryByRole('option', { name: /PM/ })).toBeNull();
});

it('keeps a 12-hour calendar’s times on the 12-hour clock', () => {
  showForm({ timeFormat: '12-hour' });
  expect(
    screen.getByRole<HTMLInputElement>('combobox', { name: 'event start time' })
      .value
  ).toBe('12:00 PM');
});

const TEAMS_REMOVAL_NOTICE =
  'Outlook can’t remove Teams from an existing event. To drop it, replace the event: guests get a new invitation with your changes and respond again.';

const OUTLOOK_CALENDAR: EventEditorCalendarOption = {
  ...WORK_CALENDAR,
  id: 'outlook-calendar',
  provider: 'outlook',
  capabilities: {
    autoDecline: true,
    emailReminders: false,
    customRecurrence: false,
    removeConference: false,
    resetRsvp: false,
    guestPolicy: false,
    conferenceProvider: 'microsoft_teams',
  },
};

const MEET_CALENDAR: EventEditorCalendarOption = {
  ...WORK_CALENDAR,
  capabilities: {
    autoDecline: true,
    emailReminders: true,
    customRecurrence: false,
    removeConference: true,
    resetRsvp: false,
    guestPolicy: true,
    conferenceProvider: 'google_meet',
  },
};

/** Opens the editor of a saved event that holds the calendar's own meeting. */
function showMeetingEdit(
  calendarOption: EventEditorCalendarOption,
  props: Partial<ComponentProps<typeof EventForm>> = {}
) {
  render(() => {
    const controller = createCalendarEventFormController({
      initialValue: {
        title: 'Customer demo',
        allDay: false,
        start: '2030-01-01T12:00',
        end: '2030-01-01T13:00',
        recurrenceLines: [],
        guests: '',
        location: '',
        description: '',
        conference:
          calendarOption.capabilities?.conferenceProvider === 'google_meet'
            ? 'google_meet'
            : 'microsoft_teams',
        calendarId: calendarOption.id,
      },
      isEdit: true,
      calendarOptions: () => [calendarOption],
      guestOptions: () => [],
    });
    return (
      <EventForm
        controller={controller}
        macroCallsEnabled
        isEdit
        disabledFields={{ calendar: true }}
        pending={false}
        onCancel={vi.fn()}
        onSubmit={vi.fn()}
        {...props}
      />
    );
  });
}

async function turnOffMeeting(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: /Video conferencing/ }));
  await user.click(screen.getByRole('option', { name: 'No meeting link' }));
}

it('turning Teams off on an Outlook event asks for a replacement until Undo brings it back', async () => {
  const user = userEvent.setup();
  const onSubmit = vi.fn();
  showMeetingEdit(OUTLOOK_CALENDAR, { onSubmit, onReplace: vi.fn() });
  const save = screen.getByRole('button', { name: 'Save' });
  expect((save as HTMLButtonElement).disabled).toBe(false);

  await user.click(screen.getByRole('button', { name: /Video conferencing/ }));
  expect(screen.queryByRole('option', { name: 'Macro call' })).toBeNull();
  await user.click(screen.getByRole('option', { name: 'No meeting link' }));

  expect(screen.getByText(TEAMS_REMOVAL_NOTICE)).toBeTruthy();
  expect(
    screen.getByRole('button', { name: /Video conferencing/ }).textContent
  ).toContain('No meeting link');
  expect((save as HTMLButtonElement).disabled).toBe(true);
  fireEvent.submit(save.closest('form')!);
  expect(onSubmit).not.toHaveBeenCalled();

  await user.click(screen.getByRole('button', { name: 'Undo' }));

  expect(screen.queryByText(TEAMS_REMOVAL_NOTICE)).toBeNull();
  expect(
    screen.getByRole('button', { name: /Video conferencing/ }).textContent
  ).toContain('Microsoft Teams');
  expect((save as HTMLButtonElement).disabled).toBe(false);
  await user.click(save);
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

it('Replace event… hands the form’s unsaved edits to the host instead of saving', async () => {
  const user = userEvent.setup();
  const onSubmit = vi.fn();
  const onReplace = vi.fn();
  showMeetingEdit(OUTLOOK_CALENDAR, { onSubmit, onReplace });

  await user.type(screen.getByRole('textbox', { name: 'Title' }), ' moved');
  await turnOffMeeting(user);
  await user.click(screen.getByRole('button', { name: 'Replace event…' }));

  expect(onReplace).toHaveBeenCalledWith(
    expect.objectContaining({
      title: 'Customer demo moved',
      conferenceChoice: 'none',
    }),
    undefined
  );
  expect(onSubmit).not.toHaveBeenCalled();
});

it('keeps Teams locked where the host cannot replace the event', () => {
  showMeetingEdit(OUTLOOK_CALENDAR);

  expect(
    (
      screen.getByRole('button', {
        name: /Video conferencing/,
      }) as HTMLButtonElement
    ).disabled
  ).toBe(true);
});

it('removing Google Meet stays an ordinary save with no notice', async () => {
  const user = userEvent.setup();
  const onSubmit = vi.fn();
  showMeetingEdit(MEET_CALENDAR, { onSubmit, onReplace: vi.fn() });

  await turnOffMeeting(user);

  expect(screen.queryByText(TEAMS_REMOVAL_NOTICE)).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({ conference: 'none' }),
    undefined
  );
});

// Exercise the shared submit control used by desktop, agent, and phone hosts.
function showComposerSave(recurring: boolean, fullWidth = false) {
  const onSubmit = vi.fn();
  let model!: ReturnType<typeof createCalendarComposer>;
  const [pending, setPending] = createSignal(false);
  render(() => {
    const controller = createCalendarEventFormController({
      initialValue: {
        title: 'Planning',
        allDay: false,
        start: '2030-01-01T12:00',
        end: '2030-01-01T13:00',
        recurrenceLines: recurring ? ['RRULE:FREQ=WEEKLY'] : [],
        guests: '',
        location: '',
        description: '',
        conference: 'none',
        calendarId: WORK_CALENDAR.id,
      },
      isEdit: true,
      calendarOptions: () => [WORK_CALENDAR],
      guestOptions: () => [],
    });
    model = createCalendarComposer({
      controller,
      isEdit: true,
      showRecurringEditNotice: recurring,
      get pending() {
        return pending();
      },
      initialMetadata: { visibility: 'public' },
      guestPolicyEditable: true,
      onSubmit,
    });
    return (
      <ComposerRoot model={model}>
        <input aria-label="Composer title" name="title" />
        <input aria-label="Composer location" name="location" />
        <ComposerSubmit fullWidth={fullWidth} />
      </ComposerRoot>
    );
  });
  const form = document.getElementById(model.ids.form);
  if (!(form instanceof HTMLFormElement))
    throw new Error('missing composer form');
  return { onSubmit, form, model, setPending };
}

it.each([
  { phone: false, scope: 'this_event', label: 'Apply to this event' },
  { phone: false, scope: 'all', label: 'Apply to all events' },
  { phone: true, scope: 'this_event', label: 'Apply to this event' },
  { phone: true, scope: 'all', label: 'Apply to all events' },
])(
  'saves the chosen $scope scope only after selection (phone=$phone)',
  async ({ phone, scope, label }) => {
    const user = userEvent.setup();
    const { onSubmit } = showComposerSave(true, phone);
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(onSubmit).not.toHaveBeenCalled();
    expect(screen.getAllByRole('menuitem')).toHaveLength(2);
    await user.click(screen.getByRole('menuitem', { name: label }));
    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit.mock.calls[0][1]).toBe(scope);
  }
);

it('opens recurring scope from Enter and uses menu keyboard navigation to save', async () => {
  const user = userEvent.setup();
  const { onSubmit } = showComposerSave(true);
  screen.getByRole('button', { name: 'Save' }).focus();
  await user.keyboard('{Enter}');
  expect(onSubmit).not.toHaveBeenCalled();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      screen.getByRole('menuitem', { name: 'Apply to this event' })
    )
  );
  await user.keyboard('{ArrowDown}{Enter}');
  expect(onSubmit).toHaveBeenCalledTimes(1);
  expect(onSubmit.mock.calls[0][1]).toBe('all');
});

it('opens recurring scope from native Enter in a form field', async () => {
  const user = userEvent.setup();
  const { onSubmit } = showComposerSave(true);
  screen.getByRole('textbox', { name: 'Composer title' }).focus();
  await user.keyboard('{Enter}');
  expect(onSubmit).not.toHaveBeenCalled();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      screen.getByRole('menuitem', { name: 'Apply to this event' })
    )
  );
  await user.keyboard('{Enter}');
  expect(onSubmit).toHaveBeenCalledTimes(1);
  expect(onSubmit.mock.calls[0][1]).toBe('this_event');
});

it('prompts on recurring form submission and preserves the draft when dismissed', async () => {
  const user = userEvent.setup();
  const { onSubmit, form, model } = showComposerSave(true);
  model.setVisibility('private');
  fireEvent.submit(form);
  expect(onSubmit).not.toHaveBeenCalled();
  expect(
    screen.getByRole('menuitem', { name: 'Apply to this event' })
  ).toBeTruthy();
  await user.keyboard('{Escape}');
  expect(model.visibility()).toBe('private');
  expect(onSubmit).not.toHaveBeenCalled();
});

it('preserves occurrence metadata restrictions and blocks a pending scope choice', async () => {
  const user = userEvent.setup();
  const { onSubmit, model, setPending } = showComposerSave(true);
  model.setVisibility('private');
  model.controller.setGuestPolicy({
    canModify: true,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  });
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await user.click(
    screen.getByRole('menuitem', { name: 'Apply to this event' })
  );
  expect(onSubmit).toHaveBeenCalledTimes(1);
  expect(onSubmit.mock.calls[0][1]).toBe('this_event');
  expect(onSubmit.mock.calls[0][2]?.visibility).toBeUndefined();
  expect(onSubmit.mock.calls[0][0].guestPolicy).toBeUndefined();
  expect(onSubmit.mock.calls[0][0].recurrenceLines).toBeUndefined();
  expect(model.visibility()).toBe('private');
  expect(model.controller.guestPolicy().canModify).toBe(true);
  setPending(true);
  model.submitWithScope('all');
  expect(onSubmit).toHaveBeenCalledTimes(1);
  setPending(false);
  model.submitWithScope('all');
  expect(onSubmit).toHaveBeenCalledTimes(2);
  expect(onSubmit.mock.calls[1][1]).toBe('all');
  expect(onSubmit.mock.calls[1][2]?.visibility).toBe('private');
  expect(onSubmit.mock.calls[1][0].guestPolicy?.canModify).toBe(true);
  expect(onSubmit.mock.calls[1][0].recurrenceLines).toEqual([
    'RRULE:FREQ=WEEKLY',
  ]);
});

it('saves a non-recurring edit directly without requesting a scope', async () => {
  const user = userEvent.setup();
  const { onSubmit } = showComposerSave(false);
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledTimes(1);
  expect(onSubmit.mock.calls[0][1]).toBeUndefined();
  expect(screen.queryByRole('menu')).toBeNull();
});

/** Opens the active composer on a saved event that holds the calendar's own meeting. */
function showComposerMeetingEdit(calendarOption: EventEditorCalendarOption) {
  const onSubmit = vi.fn();
  let model!: ReturnType<typeof createCalendarComposer>;
  render(() => {
    const controller = createCalendarEventFormController({
      initialValue: {
        title: 'Customer demo',
        allDay: false,
        start: '2030-01-01T12:00',
        end: '2030-01-01T13:00',
        recurrenceLines: [],
        guests: '',
        location: '',
        description: '',
        conference:
          calendarOption.capabilities?.conferenceProvider === 'google_meet'
            ? 'google_meet'
            : 'microsoft_teams',
        calendarId: calendarOption.id,
      },
      isEdit: true,
      calendarOptions: () => [calendarOption],
      guestOptions: () => [],
    });
    model = createCalendarComposer({
      controller,
      isEdit: true,
      pending: false,
      onSubmit,
    });
    return (
      <ComposerRoot model={model}>
        <ComposerConference
          provider={model.capabilities()?.conferenceProvider}
          value={model.state().conference}
          canKeepExisting={false}
          keepOrRemoveOnly={model.conferenceLocked()}
          onChange={(value) => controller.setField('conference', value)}
        />
        <ComposerNotices />
        <ComposerSubmit />
      </ComposerRoot>
    );
  });
  const form = document.getElementById(model.ids.form);
  if (!(form instanceof HTMLFormElement))
    throw new Error('missing composer form');
  return { onSubmit, form };
}

async function turnOffComposerMeeting(
  user: ReturnType<typeof userEvent.setup>
) {
  await user.click(screen.getByRole('button', { name: 'Video conferencing' }));
  await user.click(
    screen.getByRole('menuitemradio', { name: 'No meeting link' })
  );
}

it('holds the composer’s Save while Teams is off on an Outlook event, until Undo', async () => {
  // The menu's modal layer keeps pointer events off the page while it closes.
  const user = userEvent.setup({ pointerEventsCheck: 0 });
  const { onSubmit, form } = showComposerMeetingEdit(OUTLOOK_CALENDAR);
  const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });
  expect(save.disabled).toBe(false);
  // Before Teams is off, the note names the action that removes it.
  expect(screen.getByText(/use “Replace without meeting”/)).toBeTruthy();

  await user.click(screen.getByRole('button', { name: 'Video conferencing' }));
  expect(
    screen.queryByRole('menuitemradio', { name: 'Macro call' })
  ).toBeNull();
  await user.click(
    screen.getByRole('menuitemradio', { name: 'No meeting link' })
  );

  expect(screen.getByText(TEAMS_REMOVAL_NOTICE)).toBeTruthy();
  expect(
    screen.getByRole('button', { name: 'Video conferencing' }).textContent
  ).toContain('No meeting link');
  expect(save.disabled).toBe(true);
  fireEvent.submit(form);
  expect(onSubmit).not.toHaveBeenCalled();

  await user.click(screen.getByRole('button', { name: 'Undo' }));

  expect(screen.queryByText(TEAMS_REMOVAL_NOTICE)).toBeNull();
  expect(
    screen.getByRole('button', { name: 'Video conferencing' }).textContent
  ).toContain('Microsoft Teams');
  expect(save.disabled).toBe(false);
  await user.click(save);
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

it('lets the composer save a removed Google Meet with no notice', async () => {
  // The menu's modal layer keeps pointer events off the page while it closes.
  const user = userEvent.setup({ pointerEventsCheck: 0 });
  const { onSubmit } = showComposerMeetingEdit(MEET_CALENDAR);

  await turnOffComposerMeeting(user);

  expect(screen.queryByText(TEAMS_REMOVAL_NOTICE)).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Save' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({ conference: 'none' }),
    undefined
  );
});

/** A new event's composer whose calendars arrive while it is open. */
function showFirstSyncComposer(surface: () => JSX.Element) {
  const [calendars, setCalendars] = createSignal<EventEditorCalendarOption[]>(
    []
  );
  calendar.syncing = () => true;
  const onSubmit = vi.fn();
  let model!: ReturnType<typeof createCalendarComposer>;
  render(() => {
    const setup = createCalendarComposerSetup(
      {
        form: {
          initialValue: {
            title: 'Customer demo',
            allDay: false,
            start: '2030-01-01T12:00',
            end: '2030-01-01T13:00',
            recurrenceLines: [],
            guests: '',
            location: '',
            description: '',
            conference: 'none',
          },
          calendarOptions: calendars,
          guestOptions: () => [],
        },
      },
      () => ({ pending: false, onSubmit })
    );
    model = setup.model;
    return <ComposerRoot model={model}>{surface()}</ComposerRoot>;
  });
  const submitForm = () =>
    fireEvent.submit(document.getElementById(model.ids.form)!);
  return { onSubmit, setCalendars, submitForm };
}

it('the desktop composer waits for its first calendar to create', async () => {
  const user = userEvent.setup();
  const { onSubmit, setCalendars, submitForm } = showFirstSyncComposer(() => (
    <>
      <DesktopComposerFields />
      <DesktopComposerFooter onCancel={() => {}} />
    </>
  ));

  expect(screen.getByRole('status').textContent).toBe('Syncing your calendar…');
  expect(screen.queryByRole('button', { name: 'Create event' })).toBeNull();
  expect(screen.queryByText('Choose calendar')).toBeNull();
  const summary = screen.getByRole('button', { name: /Add reminder/ });
  summary.focus();
  submitForm();
  expect(onSubmit).not.toHaveBeenCalled();

  setCalendars([WORK_CALENDAR]);

  expect(document.activeElement).toBe(summary);
  expect(summary.textContent).toContain('Work');
  expect(screen.queryByRole('status')).toBeNull();
  await user.click(summary);
  expect(screen.getByRole('button', { name: 'Calendar' })).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Create event' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({
      title: 'Customer demo',
      calendarId: WORK_CALENDAR.id,
    }),
    undefined
  );
});

it('the desktop composer hides its calendar row while the calendar syncs', async () => {
  const user = userEvent.setup();
  const { setCalendars } = showFirstSyncComposer(() => (
    <DesktopComposerFields />
  ));

  await user.click(screen.getByRole('button', { name: /Add reminder/ }));

  expect(screen.queryByRole('button', { name: 'Calendar' })).toBeNull();
  setCalendars([WORK_CALENDAR]);
  expect(screen.getByRole('button', { name: 'Calendar' })).toBeTruthy();
});

it('the phone composer waits for its first calendar to create', async () => {
  const user = userEvent.setup();
  const { onSubmit, setCalendars, submitForm } = showFirstSyncComposer(() => (
    <MobileComposer scrollElement={() => undefined} />
  ));

  expect(screen.getByRole('status').textContent).toBe('Syncing your calendar…');
  expect(screen.queryByRole('button', { name: 'Create event' })).toBeNull();
  expect(screen.queryByText('Choose calendar')).toBeNull();
  submitForm();
  expect(onSubmit).not.toHaveBeenCalled();

  setCalendars([WORK_CALENDAR]);

  expect(screen.queryByRole('status')).toBeNull();
  expect(screen.getByText('Work')).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Create event' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({
      title: 'Customer demo',
      calendarId: WORK_CALENDAR.id,
    }),
    undefined
  );
});

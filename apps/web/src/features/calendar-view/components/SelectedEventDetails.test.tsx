/**
 * @vitest-environment jsdom
 */

import type { CalendarEvent } from '@app/features/calendar/types';
import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { ImperativeDialogHost } from '@ui';
import { batch, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SelectedEventDetails } from './SelectedEventDetails';

const mocks = vi.hoisted(() => ({
  mobile: false,
  forwardEditorOpen: false,
  openComposer: vi.fn(),
  openDocument: vi.fn(),
  deleteEvent: vi.fn(),
}));

vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => mocks.mobile }));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.openDocument }),
}));
vi.mock('@queries/calendar/calendars', () => ({
  useVisibleCalendarsQuery: () => ({ isSuccess: true, data: [] }),
}));
vi.mock('@queries/calendar/mutations', () => ({
  useDeleteCalendarEventMutation: () => ({
    mutate: mocks.deleteEvent,
    isPending: false,
  }),
}));
vi.mock(
  '@app/features/calendar-view/components/use-open-event-composer',
  () => ({
    useOpenEventComposer: () => mocks.openComposer,
  })
);
vi.mock(
  '@app/features/calendar-view/components/use-forward-event-email',
  () => ({
    useForwardEventEmail: () => vi.fn(),
  })
);
vi.mock('@app/features/calendar/hooks/create-guest-invite-controller', () => ({
  createGuestInviteController: () => ({
    editorOpen: () => false,
    forwardEditorOpen: () => mocks.forwardEditorOpen,
  }),
}));
vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarGuestInvitesFlag: () => () => false,
  useCalendarInvitationForwardFlag: () => () => false,
}));
// The sections have their own tests; exercise the overlay's actions and
// navigation/focus handoff here.
vi.mock('@app/features/calendar/components/EventDetails', () => ({
  EventDetails: () => null,
}));
vi.mock('@app/features/calendar-view/components/EventGuests', () => ({
  EventGuests: () => null,
}));
vi.mock('@app/features/calendar-view/components/EventJoinRequests', () => ({
  EventJoinRequests: () => null,
}));
vi.mock('@app/features/calendar-view/components/EventRsvpSection', () => ({
  EventRsvpSection: () => null,
}));

// jsdom has no CSS.escape. Closing the confirmation restores focus through a
// selector built from class names, from a timer that can outlive the test.
Object.defineProperty(globalThis, 'CSS', {
  value: {
    escape: (value: string) => value.replace(/[^\w-]/g, (char) => `\\${char}`),
  },
  configurable: true,
});

class ObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

const NO_CAPABILITIES = {
  editDetails: false,
  inviteGuests: false,
  removeGuests: false,
  setGuestPolicy: false,
  rsvp: false,
  organize: false,
};

function event(overrides: Partial<CalendarEvent> = {}): CalendarEvent {
  return {
    id: '["event-1","2026-10-23T19:00:00Z"]',
    eventId: 'event-1',
    occurrenceKey: '2026-10-23T19:00:00Z',
    isCancelled: false,
    isReadOnly: false,
    guestPolicy: {
      canModify: false,
      canInviteOthers: true,
      canSeeOtherGuests: true,
    },
    viewerCan: NO_CAPABILITIES,
    attendees: [
      {
        email: 'me@example.com',
        isOptional: false,
        isOrganizer: false,
        isSelf: true,
        responseStatus: 'accepted',
      },
    ],
    organizerEmail: 'host@example.com',
    recurrenceLines: [],
    title: 'Projects discussion',
    start: '2026-10-23T19:00:00Z',
    end: '2026-10-23T19:30:00Z',
    allDay: false,
    sourceCalendarIds: ['calendar-1'],
    calendarId: 'calendar-1',
    calendar: { id: 'calendar-1', name: 'Calendar', color: '#336699' },
    visibleCalendars: [],
    ...overrides,
  };
}

function showDetails(selected: CalendarEvent, initialFocusRequest = 0) {
  const boundary = document.createElement('div');
  const anchor = document.createElement('button');
  const [selection, setSelection] = createSignal<CalendarEvent | undefined>(
    selected
  );
  const [choice, setChoice] = createSignal<number | undefined>(1);
  const [focusRequest, setFocusRequest] = createSignal(initialFocusRequest);
  anchor.textContent = 'Open event details';
  anchor.onclick = () =>
    batch(() => {
      setSelection(selected);
      setChoice((previous) => (previous ?? 0) + 1);
      setFocusRequest(0);
    });
  document.body.append(boundary, anchor);
  render(() => (
    <>
      <SelectedEventDetails
        boundary={boundary}
        anchor={() => anchor}
        event={selection}
        selection={choice}
        focusRequest={focusRequest}
        timeFormat={() => '12-hour'}
        onClose={() =>
          batch(() => {
            setSelection(undefined);
            setChoice(undefined);
            setFocusRequest(0);
          })
        }
      />
      <ImperativeDialogHost />
    </>
  ));
  return Object.assign(anchor, {
    requestFocus: () => setFocusRequest((previous) => previous + 1),
  });
}

/**
 * Shows the details on a chip, and returns `redraw`, which hands the details
 * a new copy of the event on a new chip, as the grid does when a reread
 * draws the event again.
 */
function eventChip(left: number) {
  const chip = document.createElement('button');
  chip.textContent = 'Event chip';
  chip.getBoundingClientRect = () => new DOMRect(left, 200, 80, 20);
  return chip;
}

/** Shows the event on a chip the grid can draw again, as a reread does. */
function showDetailsOnChip(selected: CalendarEvent) {
  const boundary = document.createElement('div');
  // The card is also kept inside the boundary.
  boundary.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 700);
  Object.defineProperties(boundary, {
    clientWidth: { value: 1000 },
    clientHeight: { value: 700 },
  });
  const firstChip = eventChip(120);
  document.body.append(boundary, firstChip);
  const [selection, setSelection] = createSignal<CalendarEvent | undefined>(
    selected
  );
  const [chip, setChip] = createSignal<HTMLElement | undefined>(firstChip);
  const [choice, setChoice] = createSignal<number | undefined>(1);
  render(() => (
    <>
      <SelectedEventDetails
        boundary={boundary}
        anchor={chip}
        event={selection}
        selection={choice}
        timeFormat={() => '12-hour'}
        onClose={() =>
          batch(() => {
            setSelection(undefined);
            setChip(undefined);
            setChoice(undefined);
          })
        }
      />
      <ImperativeDialogHost />
    </>
  ));
  const redraw = () => {
    const next = eventChip(520);
    chip()?.replaceWith(next);
    batch(() => {
      setSelection({ ...selected });
      setChip(next);
    });
    return next;
  };
  return { redraw };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.forwardEditorOpen = false;
  vi.stubGlobal('ResizeObserver', ObserverStub);
  vi.stubGlobal('PointerEvent', MouseEvent);
  vi.stubGlobal('scrollTo', vi.fn());
});
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('desktop focus handoff', () => {
  // jsdom lays nothing out, so the tab order would count every control hidden.
  const layout = Object.getOwnPropertyDescriptor(
    Element.prototype,
    'getClientRects'
  );
  beforeEach(() => {
    mocks.mobile = false;
    Object.defineProperty(Element.prototype, 'getClientRects', {
      configurable: true,
      value: () => [new DOMRect(0, 0, 1, 1)],
    });
  });
  afterEach(() => {
    if (layout)
      Object.defineProperty(Element.prototype, 'getClientRects', layout);
  });

  it('moves focus into the labelled details card when opened from the keyboard and returns it on Escape', async () => {
    const user = userEvent.setup();
    const anchor = showDetails(event(), 1);
    const card = await screen.findByRole('dialog', {
      name: 'Projects discussion',
    });

    expect(document.activeElement).toBe(card);

    await user.tab();
    expect(card.contains(document.activeElement)).toBe(true);
    expect(document.activeElement?.tagName).toBe('BUTTON');

    // Re-activating the already-open event from the keyboard moves focus back
    // into the card without remounting it or triggering onCloseAutoFocus.
    anchor.focus();
    expect(document.activeElement).toBe(anchor);
    anchor.requestFocus();
    expect(document.activeElement).toBe(card);
    await user.tab();
    expect(card.contains(document.activeElement)).toBe(true);

    await user.keyboard('{Escape}');
    await vi.waitFor(() => expect(document.activeElement).toBe(anchor));
  });

  it('leaves the card by Tab for what follows its event, and by Shift+Tab for the event', async () => {
    const user = userEvent.setup();
    const anchor = showDetails(event(), 1);
    const card = await screen.findByRole('dialog', {
      name: 'Projects discussion',
    });
    // As in the calendar, the card's portal follows the event, and an inactive
    // page's events, inert, sit between them and what comes next.
    const boundary = document.body.firstElementChild as HTMLElement;
    const inactivePage = document.createElement('div');
    inactivePage.setAttribute('inert', '');
    inactivePage.append(document.createElement('button'));
    const next = document.createElement('button');
    next.textContent = 'Next event';
    document.body.append(boundary, inactivePage, next);
    // An editor opened inside the card keeps its own Tab order.
    const nested = document.createElement('div');
    nested.setAttribute('role', 'dialog');
    const nestedControl = document.createElement('button');
    nested.append(nestedControl);
    card.append(nested);
    card.focus();

    await user.tab({ shift: true });
    expect(document.activeElement).toBe(anchor);

    anchor.requestFocus();
    await user.tab();
    const controls = Array.from(
      card.querySelectorAll<HTMLElement>('button')
    ).filter((control) => !nested.contains(control));
    expect(controls.length).toBeGreaterThan(1);
    expect(document.activeElement).toBe(controls[0]);

    const tabInEditor = new KeyboardEvent('keydown', {
      key: 'Tab',
      bubbles: true,
      cancelable: true,
    });
    nestedControl.focus();
    nestedControl.dispatchEvent(tabInEditor);
    expect(tabInEditor.defaultPrevented).toBe(false);

    controls.at(-1)?.focus();
    await user.tab();
    expect(document.activeElement).toBe(next);

    controls[0]?.focus();
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(anchor);
    expect(card.isConnected).toBe(true);
  });

  it('does not steal focus when opened without keyboard intent', async () => {
    const outside = document.createElement('button');
    outside.textContent = 'Inbox row';
    document.body.append(outside);
    outside.focus();

    showDetails(event(), 0);
    await screen.findByRole('dialog', { name: 'Projects discussion' });

    expect(document.activeElement).toBe(outside);
  });

  it('passes a returnFocus resolver when opening Edit that follows a redrawn chip', async () => {
    const user = userEvent.setup();
    const selected = event({
      viewerCan: { ...NO_CAPABILITIES, organize: true },
    });
    const anchor = showDetails(selected, 1);

    await user.click(await screen.findByRole('button', { name: 'Edit event' }));

    expect(mocks.openComposer).toHaveBeenCalledTimes(1);
    const request = mocks.openComposer.mock.calls[0][0] as {
      returnFocus?: HTMLElement | (() => HTMLElement | undefined);
    };
    expect(typeof request.returnFocus).toBe('function');
    const resolve = request.returnFocus as () => HTMLElement | undefined;
    expect(resolve()).toBe(anchor);

    const redrawn = document.createElement('a');
    redrawn.dataset.calendarEventId = selected.id;
    const boundary = document.body.firstElementChild as HTMLElement;
    boundary.append(redrawn);
    anchor.remove();

    expect(resolve()).toBe(redrawn);
  });

  it('returns focus to the event on ordinary dismissal and reopening', async () => {
    const user = userEvent.setup();
    const anchor = showDetails(event());

    for (let attempt = 0; attempt < 2; attempt++) {
      if (attempt > 0) await user.click(anchor);
      await user.click(
        screen.getByRole('button', { name: 'Close event details' })
      );
      expect(document.activeElement).toBe(anchor);
    }
  });

  it('follows the event to its new chip when the calendar draws it again', async () => {
    // jsdom lays nothing out; the card is kept inside the viewport.
    const root = document.documentElement;
    vi.spyOn(root, 'clientWidth', 'get').mockReturnValue(1000);
    vi.spyOn(root, 'clientHeight', 'get').mockReturnValue(700);
    const user = userEvent.setup();
    const { redraw } = showDetailsOnChip(event());
    const card = await screen.findByRole('dialog');
    const positioner = () =>
      card.closest<HTMLElement>('[data-popper-positioner]')?.style.transform;
    await vi.waitFor(() => expect(positioner()).toMatch(/translate3d/));
    const before = positioner();

    const chip = redraw();
    await vi.waitFor(() => expect(positioner()).not.toBe(before));

    expect(screen.getByRole('dialog')).toBe(card);
    await user.click(
      screen.getByRole('button', { name: 'Close event details' })
    );
    expect(document.activeElement).toBe(chip);
  });
});

describe('phone drawer focus handoff', () => {
  beforeEach(() => {
    mocks.mobile = true;
  });

  it('returns focus to the event chip when a keyboard-opened drawer closes', async () => {
    const user = userEvent.setup();
    const anchor = showDetails(event(), 1);

    await user.click(
      await screen.findByRole('button', { name: 'Close event details' })
    );

    await vi.waitFor(() => expect(document.activeElement).toBe(anchor));
  });
});

describe.each([
  ['desktop popover', false],
  ['phone drawer', true],
])('in the %s', (_surface, mobile) => {
  beforeEach(() => {
    mocks.mobile = mobile;
  });

  it('stays open while the forward editor is open, so its recipients are not lost', async () => {
    mocks.forwardEditorOpen = true;
    const user = userEvent.setup();
    showDetails(event());

    await user.click(
      screen.getByRole('button', { name: 'Close event details' })
    );

    expect(
      screen.getByRole('button', { name: 'Close event details' })
    ).toBeTruthy();
  });

  it('offers no Edit on a snapshot, and deletes it as the viewer’s copy', async () => {
    const user = userEvent.setup();
    showDetails(event({ isSnapshot: true }));

    const deleteCopy = await screen.findByRole('button', {
      name: 'Delete your copy',
    });
    expect(screen.queryByRole('button', { name: 'Edit event' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete event' })).toBeNull();

    await user.click(deleteCopy);
    expect(
      await screen.findByText(
        'Delete your copy of “Projects discussion”? The shared event stays as it is.'
      )
    ).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    expect(mocks.deleteEvent).toHaveBeenCalledWith({
      eventId: 'event-1',
      calendarId: 'calendar-1',
      scope: 'all',
      recurrenceId: undefined,
      occurrenceKey: undefined,
      onRefused: expect.any(Function),
    });
  });

  it('keeps the delete confirmation open when the event is drawn again', async () => {
    const user = userEvent.setup();
    const { redraw } = showDetailsOnChip(
      event({ viewerCan: { ...NO_CAPABILITIES, organize: true } })
    );
    await user.click(
      await screen.findByRole('button', { name: 'Delete event' })
    );
    await screen.findByText('Delete “Projects discussion”?');

    redraw();
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(screen.queryByText('Delete “Projects discussion”?')).toBeTruthy();
    expect(
      screen.queryByRole('button', {
        name: 'Close event details',
        hidden: true,
      })
    ).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    expect(mocks.deleteEvent).toHaveBeenCalledTimes(1);
  });

  it('promises no notifications when deleting an event nobody else is on', async () => {
    const user = userEvent.setup();
    showDetails(event({ viewerCan: { ...NO_CAPABILITIES, organize: true } }));

    await user.click(
      await screen.findByRole('button', { name: 'Delete event' })
    );
    expect(
      await screen.findByText('Delete “Projects discussion”?')
    ).toBeTruthy();
    expect(screen.queryByText(/Guests will be notified/)).toBeNull();
  });

  it('keeps Edit for a guest the organizer does not let modify', async () => {
    showDetails(event({ viewerCan: { ...NO_CAPABILITIES, rsvp: true } }));

    expect(
      await screen.findByRole('button', { name: 'Edit event' })
    ).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete event' })).toBeTruthy();
  });
});

/**
 * @vitest-environment jsdom
 */

import {
  CalendarFocusContextProvider,
  OCCURRENCE_FOCUS_TIMEOUT_MS,
  useCalendarFocus,
} from '@app/features/calendar-view/calendar-focus-target';
import { useEntryState } from '@components/app/split-layout/entry-state';
import type { CalendarOccurrenceMove } from '@queries/calendar/graphql/mutations';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import { cleanup, render } from '@solidjs/testing-library';
import { createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createCalendarComposerSession } from '../primitives/create-calendar-composer-session';
import { createCalendarPanelState } from '../primitives/create-calendar-panel-state';
import { type CalendarEvent, TEAM_OOO_SOURCE_ID } from '../types';
import {
  CalendarViewContextProvider,
  createCalendarEventSelection,
  selectionOnPage,
  useCalendarView,
} from './CalendarViewContext';

const teamReset = vi.hoisted(() => ({
  fire: (_reset: { expired: boolean }) => {},
}));
const creates = vi.hoisted(() => ({
  creating: new Set<string>(),
  landed: new Map<string, string>(),
  answered: new Map<string, CalendarOccurrenceItem>(),
}));
/** Moving occurrences by `JSON.stringify([eventId, occurrenceKey])`, as the grid keys chips. */
const moves = vi.hoisted(() => ({
  moving: new Set<string>(),
  listeners: new Set<(move?: CalendarOccurrenceMove) => void>(),
}));

const entry = vi.hoisted(() => ({
  saved: {} as Record<string, unknown>,
  captors: new Map<string, () => unknown>(),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: {
      currentEntryState: () => entry.saved,
      registerEntryStateCaptor: (key: string, captor: () => unknown) => {
        entry.captors.set(key, captor);
        return () => entry.captors.delete(key);
      },
    },
  }),
}));
vi.mock('@queries/calendar/team-cache', () => ({
  subscribeToTeamCalendarReset: (
    onReset: (reset: { expired: boolean }) => void
  ) => {
    teamReset.fire = onReset;
    return () => {};
  },
  subscribeToTeamOutOfOfficeAnswers: () => () => {},
}));
vi.mock('@queries/calendar/graphql/mutations', () => ({
  isCalendarEventCreating: (id: string) => creates.creating.has(id),
  createdCalendarEventId: (id: string) => creates.landed.get(id),
  createdCalendarOccurrence: (id: string) => creates.answered.get(id),
  isCalendarOccurrenceMoving: (eventId: string, occurrenceKey: string) =>
    moves.moving.has(JSON.stringify([eventId, occurrenceKey])),
  onCalendarOccurrenceMoved: (
    listener: (move?: CalendarOccurrenceMove) => void
  ) => {
    moves.listeners.add(listener);
    return () => moves.listeners.delete(listener);
  },
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('../hooks/use-calendar-ui-flag', () => ({
  useCalendarTeamOooFlag: () => () => true,
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    data: {
      team: { id: 'team' },
      members: [{ user_id: 'member' }, { user_id: 'other-member' }],
    },
  }),
}));
vi.mock('../hooks/use-calendar-sources', () => ({
  useCalendarSources: () => ({
    sources: () => [],
    sourceById: () => new Map(),
    sourcesReady: () => true,
  }),
}));
const [preferences, setPreferences] = createStore<{
  hiddenSourceIds: string[];
  teamOooMemberSelections: Record<string, string[]>;
}>({ hiddenSourceIds: [], teamOooMemberSelections: {} });
vi.mock('../utils/preferences', () => ({
  useCalendarPreferences: () => [preferences, setPreferences],
}));

const EVENT = { id: 'ooo', eventId: 'ooo-1' } as CalendarEvent;
const OCCURRENCE = {
  eventId: 'ooo-2',
  occurrenceKey: '2026-11-19',
  date: new Date(2026, 10, 19),
};

function withSelection(
  run: (selection: ReturnType<typeof createCalendarEventSelection>) => void
) {
  createRoot((dispose) => {
    run(createCalendarEventSelection());
    dispose();
  });
}

function renderContexts(
  onFocusedEventIdChange?: (eventId: string | undefined) => void,
  focusedEventId?: () => string | undefined
) {
  let focus!: ReturnType<typeof useCalendarFocus>;
  let view!: ReturnType<typeof useCalendarView>;
  function Probe() {
    focus = useCalendarFocus();
    view = useCalendarView();
    return null;
  }
  render(() => (
    <CalendarFocusContextProvider>
      <CalendarViewContextProvider
        focusedEventId={focusedEventId?.()}
        onFocusedEventIdChange={onFocusedEventIdChange}
      >
        <Probe />
      </CalendarViewContextProvider>
    </CalendarFocusContextProvider>
  ));
  return { focus: () => focus, view: () => view };
}

describe('createCalendarEventSelection', () => {
  it('keeps a list selection on its row when the chip mounts', () => {
    withSelection((selection) => {
      const row = document.createElement('button');
      const chip = document.createElement('a');

      selection.select(EVENT, row, 'agenda');
      selection.reanchor(EVENT, chip);

      expect(selection.anchor()).toBe(row);
      expect(selection.origin()).toBe('agenda');
    });
  });

  it('never leaves an anchor without an event when a chip mounts with nothing selected', () => {
    withSelection((selection) => {
      const chip = document.createElement('a');

      selection.reanchor(EVENT, chip);

      expect(selection.event()).toBe(EVENT);
      expect(selection.anchor()).toBe(chip);
    });
  });

  it('keeps one key for a choice through whatever replaces its event and choosing it again, and a new one for another event', () => {
    withSelection((selection) => {
      const moved = { ...EVENT, id: 'ooo-moved' } as CalendarEvent;
      selection.select(EVENT, document.createElement('a'));
      const chosen = selection.key();
      expect(chosen).toBeDefined();

      selection.land(moved, document.createElement('a'), true);
      selection.reanchor(moved, document.createElement('a'));
      selection.refresh(moved);
      expect(selection.key()).toBe(chosen);

      selection.select(moved, document.createElement('a'));
      expect(selection.key()).toBe(chosen);

      selection.select(EVENT, document.createElement('a'));
      expect(selection.key()).toBeDefined();
      expect(selection.key()).not.toBe(chosen);

      selection.close();
      expect(selection.key()).toBeUndefined();
    });
  });

  it('moves a grid selection to the chip that replaced its own', () => {
    withSelection((selection) => {
      const chip = document.createElement('a');
      const remounted = document.createElement('a');

      selection.select(EVENT, chip);
      selection.reanchor(EVENT, remounted);

      expect(selection.anchor()).toBe(remounted);
    });
  });
});

describe('CalendarViewContext with a row waiting for its chip', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    setPreferences('hiddenSourceIds', []);
    setPreferences('teamOooMemberSelections', {});
  });

  it.each([TEAM_OOO_SOURCE_ID, 'team-ooo:member'])(
    'closes a selected team overlay when its source %s is hidden',
    (sourceId) => {
      const { view } = renderContexts();
      const event: CalendarEvent = {
        ...EVENT,
        calendar: { id: 'team-ooo:member', name: 'Team member', color: 'blue' },
        sourceCalendarIds: [TEAM_OOO_SOURCE_ID],
        teamProjection: { ownerId: 'member', kind: 'details' },
      };
      view().selectEvent(event, document.createElement('a'));
      view().setSourceVisibility('team-ooo:other-member', false);
      expect(view().selectedEvent()).toBe(event);
      view().setSourceVisibility(sourceId, false);
      expect(view().selectedEvent()).toBeUndefined();
      expect(view().selectedEventAnchor()).toBeUndefined();
      expect(view().invalidatedOccurrence()).toBeUndefined();
    }
  );

  it('keeps a card from the list open while teammates are added, and closes it when its teammate leaves', () => {
    const { view } = renderContexts();
    const event: CalendarEvent = {
      ...EVENT,
      calendar: { id: 'team-ooo:member', name: 'Team member', color: 'blue' },
      sourceCalendarIds: [TEAM_OOO_SOURCE_ID],
      teamProjection: { ownerId: 'member', kind: 'details' },
    };
    view().setTeamOooMembers(['member']);
    // With the overlay off, a card opened from the list counts as hidden.
    view().setSourceVisibility(TEAM_OOO_SOURCE_ID, false);
    view().selectEvent(event, document.createElement('button'), 'agenda');

    view().setTeamOooMembers(['member', 'other-member']);
    view().resetTeamOooMembers();
    expect(view().selectedEvent()).toBe(event);

    view().setTeamOooMembers(['other-member']);
    expect(view().selectedEvent()).toBeUndefined();
  });

  it('lets a newer selection cancel the waiting row', () => {
    const { focus, view } = renderContexts();
    const onTimeout = vi.fn();
    const chip = document.createElement('a');

    focus().focusOccurrence(OCCURRENCE, onTimeout);
    view().selectEvent(EVENT, chip);

    expect(focus().pendingTarget()).toBeUndefined();
    vi.advanceTimersByTime(OCCURRENCE_FOCUS_TIMEOUT_MS);
    expect(onTimeout).not.toHaveBeenCalled();
    expect(view().selectedEventAnchor()).toBe(chip);
  });

  it('drops the waiting row when team data resets', () => {
    const { focus } = renderContexts();
    const onTimeout = vi.fn();

    focus().focusOccurrence(OCCURRENCE, onTimeout);
    teamReset.fire({ expired: false });

    expect(focus().pendingTarget()).toBeUndefined();
    vi.advanceTimersByTime(OCCURRENCE_FOCUS_TIMEOUT_MS);
    expect(onTimeout).not.toHaveBeenCalled();
  });

  it('keeps the row waiting when an open card only changes anchor', () => {
    const { focus, view } = renderContexts();
    const chip = document.createElement('a');
    view().selectEvent(EVENT, chip);

    focus().focusOccurrence(OCCURRENCE, vi.fn());
    view().reanchorSelectedEvent(EVENT, document.createElement('a'));

    expect(focus().pendingTarget()).toMatchObject(OCCURRENCE);
  });

  it('tracks keyboard focus requests separately from mouse opens, refreshes, and reanchors', () => {
    const { view } = renderContexts();
    const chip = document.createElement('a');
    const nextChip = document.createElement('a');

    expect(view().selectedEventFocusRequest()).toBe(0);

    view().selectEvent(EVENT, chip);
    expect(view().selectedEventFocusRequest()).toBe(0);

    view().selectEvent(EVENT, chip, 'grid', { focus: true });
    const firstRequest = view().selectedEventFocusRequest();
    expect(firstRequest).toBeGreaterThan(0);

    // Re-activating the already-open event by keyboard increments the request
    // while keeping the selection key stable.
    const keyBefore = view().selectedEventKey();
    view().selectEvent(EVENT, chip, 'grid', { focus: true });
    expect(view().selectedEventKey()).toBe(keyBefore);
    expect(view().selectedEventFocusRequest()).toBeGreaterThan(firstRequest);

    const requestBeforeRedraw = view().selectedEventFocusRequest();
    view().reanchorSelectedEvent(EVENT, nextChip);
    view().refreshSelectedEvent({ ...EVENT, title: 'Renamed' });
    expect(view().selectedEventFocusRequest()).toBe(requestBeforeRedraw);

    view().selectEvent(EVENT, nextChip, 'grid');
    expect(view().selectedEventFocusRequest()).toBe(0);

    view().selectEvent(EVENT, nextChip, 'grid', { focus: true });
    expect(view().selectedEventFocusRequest()).toBeGreaterThan(0);
    view().closeEventDetails();
    expect(view().selectedEventFocusRequest()).toBe(0);
  });
});

describe('details opened on an event whose create has not landed', () => {
  const KEY = '2026-11-28T15:00:00+00:00';
  const occurrence = (eventId: string, title = 'Offsite') =>
    ({
      id: JSON.stringify([eventId, KEY]),
      eventId,
      occurrenceKey: KEY,
      title,
      sourceCalendarIds: ['calendar-1'],
      calendar: { id: 'calendar-1' },
    }) as CalendarEvent;
  const local = occurrence('local-1');
  const server = occurrence('server-1', 'Offsite (synced)');
  const page = (...events: CalendarEvent[]) =>
    new Map(events.map((event) => [event.id, event]));

  beforeEach(() => {
    creates.creating = new Set(['local-1']);
    creates.landed = new Map();
    creates.answered = new Map();
  });

  afterEach(() => {
    cleanup();
  });

  it('stays open under the local id without naming it as a destination', () => {
    // The details of another event were open, so the URL named it.
    const [focused, setFocused] = createSignal<string | undefined>('other-1');
    const { view } = renderContexts(setFocused, focused);
    view().selectEvent(occurrence('other-1'), document.createElement('a'));

    view().selectEvent(local, document.createElement('a'));
    view().refreshSelectedEventFromPage(page(server), true);

    expect(view().selectedEvent()).toBe(local);
    expect(focused()).toBeUndefined();
  });

  it('moves to the server id and its chip once the create lands', () => {
    const focused = vi.fn();
    const { view } = renderContexts(focused);
    const chip = document.createElement('a');
    view().selectEvent(local, document.createElement('a'));

    creates.creating.delete('local-1');
    creates.landed.set('local-1', 'server-1');
    view().refreshSelectedEventFromPage(page(server), true, (id) =>
      id === server.id ? chip : undefined
    );

    expect(view().selectedEvent()).toBe(server);
    expect(view().selectedEventAnchor()).toBe(chip);
    expect(focused).toHaveBeenLastCalledWith('server-1', KEY);
  });

  it('keeps a list selection on its row when the create lands', () => {
    const { view } = renderContexts();
    const row = document.createElement('button');
    view().selectEvent(local, row, 'agenda');

    creates.creating.delete('local-1');
    creates.landed.set('local-1', 'server-1');
    view().refreshSelectedEventFromPage(page(server), true, () =>
      document.createElement('a')
    );

    expect(view().selectedEvent()).toBe(server);
    expect(view().selectedEventAnchor()).toBe(row);
  });

  it('closes when the landed event is not on the page', () => {
    const { view } = renderContexts();
    view().selectEvent(local, document.createElement('a'));

    creates.creating.delete('local-1');
    creates.landed.set('local-1', 'server-1');
    view().refreshSelectedEventFromPage(page(), true);

    expect(view().selectedEvent()).toBeUndefined();
  });

  describe('when the create’s answer carries the server’s copy', () => {
    // The server's copy as the create's answer carries it: the organizer,
    // the viewer's own guest row and a join link the local copy lacks.
    const answer = {
      event: {
        id: 'server-1',
        calendarId: 'calendar-1',
        title: 'Offsite',
        time: {
          kind: 'timed',
          startsAt: KEY,
          endsAt: '2026-11-28T16:00:00+00:00',
          timeZone: 'America/New_York',
        },
        status: 'confirmed',
        isReadOnly: false,
        isSnapshot: false,
        recurrenceLines: [],
        organizerEmail: 'me@example.com',
        conferenceUrl: 'https://meet.google.com/abc-defg-hij',
        conferenceProvider: 'google_meet',
        attendees: [
          {
            email: 'me@example.com',
            isOrganizer: true,
            isSelf: true,
            isOptional: false,
            responseStatus: 'accepted',
          },
        ],
        viewerCan: {
          editDetails: true,
          inviteGuests: true,
          removeGuests: true,
          setGuestPolicy: true,
          rsvp: true,
          organize: true,
        },
      },
      occurrence: {
        eventId: 'server-1',
        occurrenceKey: KEY,
        recurrenceId: null,
        time: {
          kind: 'timed',
          startsAt: KEY,
          endsAt: '2026-11-28T16:00:00+00:00',
          timeZone: null,
        },
        isCancelled: false,
      },
    } as unknown as CalendarOccurrenceItem;
    const land = () => {
      creates.creating.delete('local-1');
      creates.landed.set('local-1', 'server-1');
      creates.answered.set('local-1', answer);
    };

    it('lands on it rather than the only other occurrence of the series the page draws', () => {
      const { view } = renderContexts();
      view().selectEvent(local, document.createElement('a'));
      land();
      const nextDay = {
        ...server,
        id: JSON.stringify(['server-1', '2026-11-29T15:00:00+00:00']),
        occurrenceKey: '2026-11-29T15:00:00+00:00',
      };

      view().refreshSelectedEventFromPage(page(nextDay), true);

      expect(view().selectedEvent()).toMatchObject({
        id: server.id,
        occurrenceKey: KEY,
      });
    });

    it('moves the details and the destination to it while the page still draws the local copy', () => {
      const focused = vi.fn();
      const { view } = renderContexts(focused);
      const chip = document.createElement('a');
      view().selectEvent(local, chip);

      land();
      view().refreshSelectedEventFromPage(page(local), true, () => undefined);

      expect(view().selectedEvent()).toMatchObject({
        id: server.id,
        eventId: 'server-1',
        conferenceUrl: 'https://meet.google.com/abc-defg-hij',
        organizerEmail: 'me@example.com',
        attendees: [expect.objectContaining({ isSelf: true })],
        viewerCan: expect.objectContaining({ rsvp: true }),
      });
      expect(view().selectedEvent()?.timeZone).toBe('America/New_York');
      expect(view().selectedEventAnchor()).toBe(chip);
      expect(focused).toHaveBeenLastCalledWith('server-1', KEY);
    });

    it('stays open until the page draws the server’s copy, then follows it', () => {
      const { view } = renderContexts();
      view().selectEvent(local, document.createElement('a'));
      land();
      view().refreshSelectedEventFromPage(page(local), true);

      view().refreshSelectedEventFromPage(page(local), true);
      expect(view().selectedEvent()?.eventId).toBe('server-1');

      view().refreshSelectedEventFromPage(page(server), true);
      expect(view().selectedEvent()).toBe(server);
    });

    it('closes when the page drops the local copy without drawing the server’s', () => {
      const { view } = renderContexts();
      view().selectEvent(local, document.createElement('a'));
      land();
      view().refreshSelectedEventFromPage(page(local), true);

      view().refreshSelectedEventFromPage(page(), true);

      expect(view().selectedEvent()).toBeUndefined();
    });

    it('keeps the local chip as the selected one without moving the details back to it', () => {
      const { view } = renderContexts();
      view().selectEvent(local, document.createElement('a'));
      land();
      view().refreshSelectedEventFromPage(page(local), true);
      const selected = view().selectedEvent();
      if (!selected) throw new Error('the details closed');

      expect(selectionOnPage(selected, page(local))).toBe(local);
      const remounted = document.createElement('a');
      view().reanchorSelectedEvent(local, remounted);

      expect(view().selectedEvent()?.eventId).toBe('server-1');
      expect(view().selectedEventAnchor()).toBe(remounted);
    });

    it('names the server id when the local chip is opened again', () => {
      const [focused, setFocused] = createSignal<string | undefined>();
      const { view } = renderContexts(setFocused, focused);
      view().selectEvent(local, document.createElement('a'));
      land();
      view().refreshSelectedEventFromPage(page(local), true);

      view().closeEventDetails();
      view().selectEvent(local, document.createElement('a'));

      expect(focused()).toBe('server-1');
      expect(view().selectedEvent()).toBe(local);
    });
  });
});

describe('details opened on an event that was just moved', () => {
  const FROM = '2026-11-28T15:00:00+00:00';
  const TO = '2026-11-28T16:00:00+00:00';
  // The grid keys a chip by its event and occurrence key; a standalone
  // event's key is its start, so a move gives its chip a new id.
  const occurrence = (occurrenceKey: string, start = occurrenceKey) =>
    ({
      id: JSON.stringify(['event-1', occurrenceKey]),
      eventId: 'event-1',
      occurrenceKey,
      start,
      title: 'Planning',
      sourceCalendarIds: ['calendar-1'],
      calendar: { id: 'calendar-1' },
      recurrenceLines: [] as string[],
    }) as CalendarEvent;
  const moved = occurrence(FROM, TO);
  const saved = occurrence(TO);
  const page = (...events: CalendarEvent[]) =>
    new Map(events.map((event) => [event.id, event]));
  const ref = JSON.stringify(['event-1', FROM]);
  const announce = (move?: CalendarOccurrenceMove) => {
    for (const listener of moves.listeners) listener(move);
  };
  /** The move's answer names the saved occurrence, and the move ends. */
  const answer = () => {
    announce({
      from: { eventId: 'event-1', occurrenceKey: FROM },
      to: { eventId: 'event-1', occurrenceKey: TO },
    });
    moves.moving.delete(ref);
    announce();
  };

  beforeEach(() => {
    creates.creating = new Set();
    creates.landed = new Map();
    creates.answered = new Map();
    moves.moving = new Set([ref]);
  });

  afterEach(() => {
    cleanup();
  });

  it('stay open while the move waits for its answer, though the page no longer draws its occurrence', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));

    view().refreshSelectedEventFromPage(page(saved), true);

    expect(view().selectedEvent()).toBe(moved);
  });

  it('follow it to the saved occurrence and its chip, and keep naming the event', () => {
    const focused = vi.fn();
    const { view } = renderContexts(focused);
    const chip = document.createElement('a');
    view().selectEvent(moved, document.createElement('a'));

    answer();
    view().refreshSelectedEventFromPage(page(saved), true, (id) =>
      id === saved.id ? chip : undefined
    );

    expect(view().selectedEvent()).toBe(saved);
    expect(view().selectedEventAnchor()).toBe(chip);
    expect(focused).toHaveBeenLastCalledWith('event-1', TO);
  });

  it('follow it while the page still draws the occurrence it moved from', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));

    answer();
    view().refreshSelectedEventFromPage(
      page(occurrence(FROM), saved),
      true,
      () => undefined
    );

    expect(view().selectedEvent()).toBe(saved);
  });

  it('stay on the occurrence the page draws until it draws the saved one', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));
    answer();

    view().refreshSelectedEventFromPage(page(moved), true);
    expect(view().selectedEvent()).toBe(moved);

    view().refreshSelectedEventFromPage(page(saved), true);
    expect(view().selectedEvent()).toBe(saved);
  });

  it('keep a list selection on its row', () => {
    const { view } = renderContexts();
    const row = document.createElement('button');
    view().selectEvent(moved, row, 'agenda');

    answer();
    view().refreshSelectedEventFromPage(page(saved), true, () =>
      document.createElement('a')
    );

    expect(view().selectedEvent()).toBe(saved);
    expect(view().selectedEventAnchor()).toBe(row);
  });

  it('follow a standalone event to its one occurrence when the answer did not say which replaced it', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));

    moves.moving.delete(ref);
    announce();
    view().refreshSelectedEventFromPage(page(saved), true);

    expect(view().selectedEvent()).toBe(saved);
  });

  it('keep following through the chip remounting before the page draws the saved occurrence', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));
    answer();

    view().reanchorSelectedEvent(moved, document.createElement('a'));
    view().refreshSelectedEventFromPage(page(saved), true);

    expect(view().selectedEvent()).toBe(saved);
  });

  it('never lead a later selection to where an earlier move went', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));
    answer();
    view().refreshSelectedEventFromPage(page(saved), true);
    view().closeEventDetails();

    // The event now repeats, and an instance takes the key the move left.
    const instance = { ...occurrence(FROM), recurrenceId: FROM };
    view().selectEvent(instance, document.createElement('a'));
    view().refreshSelectedEventFromPage(page(instance, saved), true);

    expect(view().selectedEvent()).toBe(instance);
  });

  it('follow a second move made before the page drew the first', () => {
    const LATER = '2026-11-28T17:00:00+00:00';
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));
    answer();

    announce({
      from: { eventId: 'event-1', occurrenceKey: TO },
      to: { eventId: 'event-1', occurrenceKey: LATER },
    });
    const later = occurrence(LATER);
    view().refreshSelectedEventFromPage(page(later), true);

    expect(view().selectedEvent()).toBe(later);
  });

  it('follow only the move of the occurrence they show', () => {
    const { view } = renderContexts();
    const other = occurrence('2026-11-29T15:00:00+00:00');
    view().selectEvent(other, document.createElement('a'));

    answer();
    view().refreshSelectedEventFromPage(page(other, saved), true);

    expect(view().selectedEvent()).toBe(other);
  });

  it('close when the page draws neither occurrence', () => {
    const { view } = renderContexts();
    view().selectEvent(moved, document.createElement('a'));

    answer();
    view().refreshSelectedEventFromPage(page(), true);

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('stay on a series occurrence moved alone, which keeps its key', () => {
    const SERIES_KEY = '2026-11-27T15:00:00+00:00';
    const instance = {
      ...occurrence(SERIES_KEY),
      recurrenceId: SERIES_KEY,
      recurrenceLines: ['RRULE:FREQ=DAILY'],
    };
    const movedInstance = { ...instance, start: '2026-11-27T17:00:00+00:00' };
    const { view } = renderContexts();
    view().selectEvent(instance, document.createElement('a'));
    moves.moving.add(JSON.stringify(['event-1', SERIES_KEY]));

    view().refreshSelectedEventFromPage(page(movedInstance), true);
    moves.moving.clear();
    view().refreshSelectedEventFromPage(page(movedInstance), true);

    expect(view().selectedEvent()).toBe(movedInstance);
  });
});

describe('details opened on an event another tab or device moves', () => {
  const FROM = '2026-11-28T15:00:00+00:00';
  const TO = '2026-11-29T15:00:00+00:00';
  // No move in this tab says where it went: only the page shows it, under the
  // key its new start gives it.
  const occurrence = (occurrenceKey: string, recurrenceLines: string[] = []) =>
    ({
      id: JSON.stringify(['event-1', occurrenceKey]),
      eventId: 'event-1',
      occurrenceKey,
      start: occurrenceKey,
      title: 'Planning',
      sourceCalendarIds: ['calendar-1'],
      calendar: { id: 'calendar-1' },
      recurrenceLines,
    }) as CalendarEvent;
  const before = occurrence(FROM);
  const after = occurrence(TO);
  const page = (...events: CalendarEvent[]) =>
    new Map(events.map((event) => [event.id, event]));

  beforeEach(() => {
    creates.creating = new Set();
    creates.landed = new Map();
    creates.answered = new Map();
    moves.moving = new Set();
  });

  afterEach(() => {
    cleanup();
  });

  it('follow a standalone event to its new time and chip, and name where it went', () => {
    const focused = vi.fn();
    const { view } = renderContexts(focused);
    const chip = document.createElement('a');
    view().selectEvent(before, document.createElement('a'));

    view().refreshSelectedEventFromPage(page(after), true, (id) =>
      id === after.id ? chip : undefined
    );

    expect(view().selectedEvent()).toBe(after);
    expect(view().selectedEventAnchor()).toBe(chip);
    expect(focused).toHaveBeenLastCalledWith('event-1', TO, true);
  });

  it('keep the choice they were opened for, so the details stay mounted through the follow', () => {
    const { view } = renderContexts();
    view().selectEvent(before, document.createElement('a'));
    const chosen = view().selectedEventKey();

    view().refreshSelectedEventFromPage(page(after), true);
    view().reanchorSelectedEvent(after, document.createElement('a'));

    expect(view().selectedEvent()).toBe(after);
    expect(chosen).toBeDefined();
    expect(view().selectedEventKey()).toBe(chosen);
  });

  it('leave the event’s notifications alone when its chip mounts after the follow', () => {
    const focused = vi.fn();
    const { view } = renderContexts(focused);
    view().selectEvent(before, document.createElement('a'));
    view().refreshSelectedEventFromPage(page(after), true);
    const chip = document.createElement('a');

    view().reanchorSelectedEvent(after, chip);

    expect(view().selectedEventAnchor()).toBe(chip);
    expect(focused).toHaveBeenLastCalledWith('event-1', TO, true);
  });

  it('name the event again once the person chooses the chip it followed to', () => {
    const focused = vi.fn();
    const { view } = renderContexts(focused);
    view().selectEvent(before, document.createElement('a'));
    view().refreshSelectedEventFromPage(page(after), true);
    view().selectEvent(after, document.createElement('a'));
    focused.mockClear();

    view().reanchorSelectedEvent(after, document.createElement('a'));

    expect(focused).toHaveBeenCalledExactlyOnceWith('event-1');
  });

  it('wait for the page to be current before following', () => {
    const { view } = renderContexts();
    view().selectEvent(before, document.createElement('a'));

    view().refreshSelectedEventFromPage(page(after), false);
    expect(view().selectedEvent()).toBe(before);

    view().refreshSelectedEventFromPage(page(after), true);
    expect(view().selectedEvent()).toBe(after);
  });

  it('close for a series occurrence, which another occurrence never stands for', () => {
    const RULE = ['RRULE:FREQ=WEEKLY'];
    const { view } = renderContexts();
    view().selectEvent(occurrence(FROM, RULE), document.createElement('a'));

    view().refreshSelectedEventFromPage(page(occurrence(TO, RULE)), true);

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('close for a changed occurrence of a series, which carries no rule', () => {
    const { view } = renderContexts();
    view().selectEvent(
      { ...before, recurrenceId: FROM },
      document.createElement('a')
    );

    view().refreshSelectedEventFromPage(page(after), true);

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('close when the event became a series elsewhere', () => {
    const { view } = renderContexts();
    view().selectEvent(before, document.createElement('a'));

    view().refreshSelectedEventFromPage(
      page(occurrence(TO, ['RRULE:FREQ=WEEKLY'])),
      true
    );

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('close when the page draws the event more than once', () => {
    const { view } = renderContexts();
    view().selectEvent(before, document.createElement('a'));

    view().refreshSelectedEventFromPage(
      page(after, occurrence('2026-11-30T15:00:00+00:00')),
      true
    );

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('close a teammate’s card rather than follow it', () => {
    const teammate = {
      ...before,
      teamProjection: { ownerId: 'member', kind: 'busy' as const },
    };
    const { view } = renderContexts();
    view().selectEvent(teammate, document.createElement('a'));

    view().refreshSelectedEventFromPage(page(after), true);

    expect(view().selectedEvent()).toBeUndefined();
  });

  it('leave a list selection on what its list shows', () => {
    const { view } = renderContexts();
    view().selectEvent(before, document.createElement('button'), 'agenda');

    view().refreshSelectedEventFromPage(page(after), true);

    expect(view().selectedEvent()).toBe(before);
  });
});

// Exercise the real split entry captor with the same adapter the composer host uses.
describe('pinned event entry restoration', () => {
  const first = {
    ...EVENT,
    id: 'first',
    eventId: 'first',
    occurrenceKey: 'first-key',
    start: '2026-11-19T10:00:00+00:00',
    end: '2026-11-19T11:00:00+00:00',
    allDay: false,
    sourceCalendarIds: ['visible'],
  };
  const second = {
    ...first,
    id: 'second',
    eventId: 'first',
    occurrenceKey: 'second-key',
  };
  const range = {
    start: new Date('2026-11-19T00:00:00+00:00'),
    end: new Date('2026-11-20T00:00:00+00:00'),
  };
  const page = (...events: CalendarEvent[]) =>
    new Map(events.map((event) => [event.id, event]));
  let view!: ReturnType<typeof useCalendarView>;
  let panels!: ReturnType<typeof createCalendarPanelState>;
  const mount = () => {
    render(() => (
      <CalendarFocusContextProvider>
        <CalendarViewContextProvider>
          <Probe />
        </CalendarViewContextProvider>
      </CalendarFocusContextProvider>
    ));
  };
  function Probe() {
    view = useCalendarView();
    const [pinnedOccurrence, setPinnedOccurrence] = useEntryState<
      { eventId: string; occurrenceKey: string } | undefined
    >('calendar.pinnedOccurrence', { default: undefined });
    panels = createCalendarPanelState({
      event: view.selectedEvent,
      sessions: createCalendarComposerSession({
        confirmDiscard: async () => true,
      }),
      open: async () => undefined,
      pinnedOccurrence,
      setPinnedOccurrence,
      invalidatedOccurrence: view.invalidatedOccurrence,
    });
    return null;
  }
  const capture = () => {
    entry.saved = Object.fromEntries(
      [...entry.captors].map(([key, captor]) => [key, captor()])
    );
    cleanup();
  };
  beforeEach(() => {
    entry.saved = {};
    entry.captors.clear();
    creates.creating.clear();
    moves.moving.clear();
  });
  afterEach(() => cleanup());

  it('restores an occurrence only after selection matches and then follows live selection', () => {
    mount();
    view.selectEvent(first, document.createElement('a'));
    panels.setCardPinned(true);
    expect(panels.leftPanelPinned()).toBe(true);
    capture();
    expect(entry.saved['calendar.pinnedOccurrence']).toEqual({
      eventId: 'first',
      occurrenceKey: 'first-key',
    });

    mount();
    expect(panels.leftPanelPinned()).toBe(false);
    view.selectEvent(second, document.createElement('a'));
    expect(panels.leftPanelPinned()).toBe(false);
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual({
      eventId: 'first',
      occurrenceKey: 'first-key',
    });
    view.closeEventDetails();
    view.selectEvent(first, document.createElement('a'));
    expect(panels.leftPanelPinned()).toBe(true);
    view.selectEvent(second, document.createElement('a'));
    expect(panels.leftPanelPinned()).toBe(true);
    capture();
    expect(entry.saved['calendar.pinnedOccurrence']).toEqual({
      eventId: 'first',
      occurrenceKey: 'second-key',
    });
  });

  it('keeps intent through non-authoritative closure and clears it when ready page data proves absence', () => {
    entry.saved = {
      'calendar.pinnedOccurrence': {
        eventId: 'first',
        occurrenceKey: 'first-key',
      },
    };
    mount();
    view.selectEvent(first, document.createElement('a'));
    view.refreshSelectedEventFromPage(page(), false);
    expect(panels.leftPanelPinned()).toBe(true);
    view.closeEventDetails();
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual(
      entry.saved['calendar.pinnedOccurrence']
    );
    view.selectEvent(first, document.createElement('a'));
    view.refreshSelectedEventFromPage(page(), true, undefined, range);
    expect(view.invalidatedOccurrence()).toEqual({
      eventId: 'first',
      occurrenceKey: 'first-key',
    });
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toBeUndefined();
  });

  it.each([
    undefined,
    {
      start: new Date('2026-12-01T00:00:00+00:00'),
      end: new Date('2026-12-02T00:00:00+00:00'),
    },
  ])(
    'retains pin intent when a ready page cannot prove this occurrence is missing: %s',
    (otherRange) => {
      entry.saved = {
        'calendar.pinnedOccurrence': {
          eventId: 'first',
          occurrenceKey: 'first-key',
        },
      };
      mount();
      view.selectEvent(first, document.createElement('a'));
      view.refreshSelectedEventFromPage(page(), true, undefined, otherRange);
      expect(view.invalidatedOccurrence()).toBeUndefined();
      expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual(
        entry.saved['calendar.pinnedOccurrence']
      );
    }
  );

  it('keeps the restored occurrence when a different selection disappears or an agenda row closes', () => {
    entry.saved = {
      'calendar.pinnedOccurrence': {
        eventId: 'first',
        occurrenceKey: 'first-key',
      },
    };
    mount();
    view.selectEvent(second, document.createElement('a'));
    view.refreshSelectedEventFromPage(page(), true, undefined, range);
    expect(view.invalidatedOccurrence()).toEqual({
      eventId: 'first',
      occurrenceKey: 'second-key',
    });
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual(
      entry.saved['calendar.pinnedOccurrence']
    );
    view.selectEvent(first, document.createElement('button'), 'agenda');
    view.refreshSelectedEventFromPage(page(), true);
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual(
      entry.saved['calendar.pinnedOccurrence']
    );
  });
  it('does not invalidate intent for team projection shortcuts or explicit unpin followed by selection', () => {
    entry.saved = {
      'calendar.pinnedOccurrence': {
        eventId: 'first',
        occurrenceKey: 'first-key',
      },
    };
    mount();
    const projected = {
      ...first,
      teamProjection: { ownerId: 'one', kind: 'details' as const },
    };
    view.selectEvent(projected, document.createElement('a'));
    view.refreshSelectedEventFromPage(page(), true, undefined, range);
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toEqual(
      entry.saved['calendar.pinnedOccurrence']
    );
    view.selectEvent(first, document.createElement('a'));
    panels.setCardPinned(false);
    view.selectEvent(second, document.createElement('a'));
    expect(panels.leftPanelPinned()).toBe(false);
    expect(entry.captors.get('calendar.pinnedOccurrence')?.()).toBeUndefined();
  });
});

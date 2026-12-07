import '@fontsource-variable/inter';
import '../../../index.css';
import { Button, ImperativeDialogHost } from '@ui';
import { createSignal, For, onCleanup, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../../calendar/components/CalendarEmbed';
import {
  type CalendarEvent,
  mapCalendarOccurrence,
} from '../../calendar/types';
import { consumeSuppressedCalendarDateSelection } from '../../calendar/utils/open-event-outside-press';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { SelectedCalendarEvent } from '../views/SelectedCalendarEvent';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

const params = new URLSearchParams(location.search);
// `?addresses=long` adds a named guest and an address-only guest whose
// addresses have no spaces, so they must break inside their rows.
const longAddressGuests: CalendarEvent['attendees'] =
  params.get('addresses') === 'long'
    ? [
        'quarterly.planning.review.coordinator.northeast@facilities-and-operations.example.com',
        'shared.conference.room.booking.notifications@resource-scheduling.example.com',
      ].map((email) => ({
        email,
        isOptional: false,
        isOrganizer: false,
        isSelf: false,
        responseStatus: 'accepted',
      }))
    : [];
const GUEST_CAPABILITIES: CalendarEvent['viewerCan'] = {
  editDetails: false,
  inviteGuests: false,
  removeGuests: false,
  setGuestPolicy: false,
  rsvp: true,
  organize: false,
};
// `?viewer=` shows the event as someone other than its organizer sees it:
// `snapshot` is the copy of a shared meeting kept for a channel, and
// `hidden-guests` a guest whose organizer hides the guest list.
function asViewer(event: CalendarEvent): CalendarEvent {
  const viewer = params.get('viewer');
  if (viewer === 'snapshot')
    return { ...event, isSnapshot: true, viewerCan: GUEST_CAPABILITIES };
  if (viewer === 'hidden-guests')
    return {
      ...event,
      viewerCan: GUEST_CAPABILITIES,
      organizerEmail: 'alex@example.com',
      guestPolicy: {
        canModify: false,
        canInviteOthers: false,
        canSeeOtherGuests: false,
      },
      attendees: event.attendees.slice(0, 2).map((attendee) => ({
        ...attendee,
        isOrganizer: !attendee.isSelf,
      })),
    };
  return event;
}
// `?description=address` describes the event with a bare web address.
const description =
  params.get('description') === 'address'
    ? 'Read the agenda at https://example.com/agenda before we meet.'
    : 'Walk through the roadmap and agree on owners.';
const calendar = { id: 'calendar-1', name: 'Calendar', color: '#609fe2' };
// `?call=meet` gives the event a Google Meet call.
const callFields: Partial<CalendarEvent> =
  params.get('call') === 'meet'
    ? {
        conferenceProvider: 'google_meet',
        conferenceUrl: 'https://meet.google.com/abc-defg-hij',
      }
    : {};
const sampleEvent: CalendarEvent = {
  id: 'planning-review',
  eventId: 'event-1',
  occurrenceKey: '2026-10-29T19:00:00Z',
  title: 'Planning review',
  start: '2026-10-29T19:00:00Z',
  end: '2026-10-29T20:00:00Z',
  allDay: false,
  isCancelled: false,
  isReadOnly: false,
  description,
  recurrenceLines: [],
  guestPolicy: {
    canModify: false,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  },
  viewerCan: {
    editDetails: true,
    inviteGuests: true,
    removeGuests: true,
    setGuestPolicy: true,
    rsvp: true,
    organize: true,
  },
  attendees: [
    {
      email: 'you@example.com',
      isOptional: false,
      isOrganizer: true,
      isSelf: true,
      responseStatus: 'accepted',
    },
    {
      email: 'alex@example.com',
      isOptional: false,
      isOrganizer: false,
      isSelf: false,
      responseStatus: 'accepted',
    },
    {
      email: 'sam@example.com',
      isOptional: false,
      isOrganizer: false,
      isSelf: false,
      responseStatus: 'needs_action',
    },
    ...longAddressGuests,
  ],
  organizerEmail: 'you@example.com',
  sourceCalendarIds: [calendar.id],
  calendarId: calendar.id,
  calendar,
  visibleCalendars: [calendar],
  ...callFields,
};

// `?series` shows a weekly series held on Thursdays at 9 pm in New York,
// mapped as the grid maps it: the server sends an occurrence's time without a
// zone, which only the series' own time names. `?series=utc` is the same
// series as Outlook can keep one it imported from another calendar's
// invitation: in UTC, repeating on Fridays.
function seriesEvent(): CalendarEvent {
  const seriesZone =
    params.get('series') === 'utc'
      ? { timeZone: 'Etc/UTC', byDay: 'FR' }
      : { timeZone: 'America/New_York', byDay: 'TH' };
  const series = {
    kind: 'timed' as const,
    startsAt: '2026-10-30T01:00:00Z',
    endsAt: '2026-10-30T02:00:00Z',
  };
  return mapCalendarOccurrence(
    {
      event: {
        id: 'event-weekly',
        ownerId: 'macro|you@example.com',
        icalUid: 'event-weekly@example.com',
        calendarId: calendar.id,
        title: sampleEvent.title,
        description,
        status: 'confirmed',
        visibility: 'default',
        transparency: 'opaque',
        eventType: 'default',
        time: { ...series, timeZone: seriesZone.timeZone },
        recurrenceLines: [`RRULE:FREQ=WEEKLY;BYDAY=${seriesZone.byDay}`],
        sequence: 0,
        isReadOnly: false,
        guestPolicy: sampleEvent.guestPolicy,
        isSnapshot: false,
        viewerCan: sampleEvent.viewerCan,
        attendees: sampleEvent.attendees,
        organizerEmail: sampleEvent.organizerEmail,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-01T00:00:00Z',
      },
      occurrence: {
        eventId: 'event-weekly',
        occurrenceKey: series.startsAt,
        time: series,
        isCancelled: false,
      },
    },
    { sourceById: new Map([[calendar.id, calendar]]) }
  );
}

const shownEvent = asViewer(params.has('series') ? seriesEvent() : sampleEvent);

// `?grid` puts the event's week under it as a selectable grid, wired as the
// calendar page wires it: a selection the dismissing press armed is dropped,
// and any other is listed as a new event.
const showGrid = params.has('grid');

// `?follow` lets the test move the event elsewhere, as another tab or device
// does, in the two steps the calendar's selection can take without anyone
// choosing the event again: `window.detailsFixture.moveElsewhere()` lands the
// details on the occurrence that replaced it while its old chip is gone and
// the new one not drawn yet, and `drawMovedChip()` moves them onto the new chip.
const follow = params.has('follow');
const movedEvent: CalendarEvent = {
  ...shownEvent,
  id: JSON.stringify([shownEvent.eventId, '2026-10-30T19:00:00Z']),
  occurrenceKey: '2026-10-30T19:00:00Z',
  start: '2026-10-30T19:00:00Z',
  end: '2026-10-30T20:00:00Z',
};

// `?follow=created` opens an event this tab just created, under its local id,
// and `window.detailsFixture.landServerCopy()` replaces it with the server's
// copy, as a create's landing does.
const followsCreate = params.get('follow') === 'created';
const localCopy: CalendarEvent = {
  ...shownEvent,
  eventId: 'local-event-1',
  id: JSON.stringify(['local-event-1', shownEvent.occurrenceKey]),
};

declare global {
  interface Window {
    detailsFixture: {
      moveElsewhere: () => void;
      drawMovedChip: () => void;
      landServerCopy: () => void;
    };
  }
}

/** An event the viewer organizes, its chip placed `?top=` px down the page. */
function Fixture() {
  const [selection, setSelection] = createSignal<number>();
  let choices = 0;
  const [moved, setMoved] = createSignal(false);
  const [movedChipDrawn, setMovedChipDrawn] = createSignal(false);
  const [serverCopy, setServerCopy] = createSignal(!followsCreate);
  window.detailsFixture = {
    moveElsewhere: () => setMoved(true),
    drawMovedChip: () => setMovedChipDrawn(true),
    landServerCopy: () => setServerCopy(true),
  };
  const [boundary, setBoundary] = createSignal<HTMLDivElement>();
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  const [movedAnchor, setMovedAnchor] = createSignal<HTMLButtonElement>();
  const [message, setMessage] = createSignal('');
  const onMessage = (event: Event) => {
    if (event instanceof CustomEvent && typeof event.detail === 'string')
      setMessage(event.detail);
  };
  document.addEventListener('calendar-preview-message', onMessage);
  onCleanup(() =>
    document.removeEventListener('calendar-preview-message', onMessage)
  );
  const [created, setCreated] = createSignal<string[]>([]);
  return (
    <main
      ref={setBoundary}
      class="relative h-dvh overflow-hidden bg-page p-4 text-ink"
      classList={{ 'calendar-view': showGrid }}
    >
      <Show when={showGrid}>
        <div class="absolute inset-0">
          <CalendarEmbed
            initialDate={new Date(sampleEvent.start)}
            events={[]}
            eventsById={new Map()}
            settings={{
              initialView: 'timeGridWeek',
              showDayHeaders: true,
              showWeekends: true,
              weekStartsOn: 0,
              timeFormat: '12-hour',
            }}
            selection={{
              color: calendar.color,
              onDateSelect: (selection) => {
                selection.view.calendar.unselect();
                if (consumeSuppressedCalendarDateSelection()) return;
                setCreated((list) => [...list, selection.startStr]);
              },
            }}
          />
        </div>
        <ul aria-label="New events" class="absolute top-4 right-4 z-10">
          <For each={created()}>{(start) => <li>{start}</li>}</For>
        </ul>
      </Show>
      <Show when={message()}>
        <p
          role="status"
          aria-label="Preview action"
          class="text-sm text-ink-muted"
        >
          {message()}
        </p>
      </Show>
      <Show when={!moved()}>
        <div
          class="absolute left-[30%] z-10 w-40"
          style={{ top: `${Number(params.get('top') ?? 40)}px` }}
        >
          <Button
            ref={setAnchor}
            variant="secondary"
            size="md"
            fullWidth
            onClick={() => setSelection(++choices)}
          >
            Planning review
          </Button>
        </div>
      </Show>
      <Show when={follow}>
        <div
          class="absolute top-40 left-[45%] z-10 w-40"
          classList={{ invisible: !movedChipDrawn() }}
        >
          <Button
            ref={setMovedAnchor}
            variant="secondary"
            size="md"
            fullWidth
            onClick={() => setSelection(++choices)}
          >
            Planning review
          </Button>
        </div>
      </Show>
      <Show when={boundary()}>
        {(element) => (
          <SelectedCalendarEvent
            boundary={element()}
            anchor={() => (movedChipDrawn() ? movedAnchor() : anchor())}
            event={() => {
              if (selection() === undefined) return undefined;
              if (moved()) return movedEvent;
              return serverCopy() ? shownEvent : localCopy;
            }}
            selection={selection}
            timeFormat={() => '12-hour'}
            onClose={() => setSelection(undefined)}
          />
        )}
      </Show>
      <ImperativeDialogHost />
    </main>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);

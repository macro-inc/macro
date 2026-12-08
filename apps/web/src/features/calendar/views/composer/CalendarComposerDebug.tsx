/**
 * Debug page for the event composer's parts: each row at rest (left) and open
 * (right), per variant, then the whole composer assembled from the same parts
 * for a new and an existing event. Each pair and composer edits its own local
 * draft; Save records the submit on the page and writes nothing. The phone
 * sheet's groups and whole composer follow at a phone's width; "Touch
 * styles" applies the touch sizes a phone gets. Mounted at
 * `/debug/calendar-composer-debug` in local builds.
 */

import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import { Button, Layer } from '@ui';
import { addDays, addMinutes, format, nextWednesday, set } from 'date-fns';
import {
  createSignal,
  For,
  type JSX,
  onCleanup,
  type ParentProps,
} from 'solid-js';
import {
  CalendarCallSummary,
  CallJoinPreview,
  CallMark,
} from '../../components/call/CalendarCallPresentation';
import { EventComposer } from '../../components/composer/EventComposer';
import {
  calendarEventToEditorInitialValues,
  defaultEditorInitialValues,
  type EventEditorInitialValues,
} from '../../components/composer/event-form-model';
import { PhoneComposerMenuRoot } from '../../components/composer/phone-menu/PhoneComposerMenuRoot';
import { ComposerRecurrence } from '../../components/composer/recurrence/ComposerRecurrence';
import { CustomRecurrencePanel } from '../../components/composer/recurrence/CustomRecurrenceDialog';
import { ComposerRow } from '../../components/composer/rows/ComposerRow';
import { PhoneCalendarGroup } from '../../components/composer/rows/PhoneCalendarGroup';
import { PhoneDateGroup } from '../../components/composer/rows/PhoneDateGroup';
import { PhoneGuestsGroup } from '../../components/composer/rows/PhoneGuestsGroup';
import { useCalendarComposer } from '../../context/calendar-composer-context';
import { useEventEditor } from '../../hooks/use-event-editor';
import { createCalendarComposerSetup } from '../../primitives/create-calendar-composer-setup';
import type { CalendarEvent } from '../../types';
// ast-grep-ignore: tsx-views-no-mobile-imports -- The parts gallery shows the phone composer beside the desktop one; it is no product view.
import { MobileComposer } from './mobile/MobileComposer';

type Variant =
  | 'empty'
  | 'filled'
  | 'existing'
  | 'guest copy'
  | 'error'
  | 'multi-day'
  | 'all-day multi-day';

type DebugDraft = {
  event?: CalendarEvent;
  values?: Partial<EventEditorInitialValues>;
  saveError?: string;
};

const DATETIME_VALUE = "yyyy-MM-dd'T'HH:mm";
const DATE_VALUE = 'yyyy-MM-dd';
const START = set(addDays(new Date(), 1), {
  hours: 10,
  minutes: 0,
  seconds: 0,
  milliseconds: 0,
});

/** A range over days: Wednesday 2pm to Thursday 11am. */
const WEDNESDAY = set(nextWednesday(new Date()), {
  hours: 14,
  minutes: 0,
  seconds: 0,
  milliseconds: 0,
});

function attendee(
  email: string,
  options: Partial<CalendarAttendee> = {}
): CalendarAttendee {
  return {
    email,
    isOptional: false,
    isOrganizer: false,
    isSelf: false,
    responseStatus: 'accepted',
    ...options,
  };
}

const CALENDAR = { id: 'debug-calendar', name: 'Calendar', color: '#609fe2' };

const EXISTING: CalendarEvent = {
  id: 'debug-existing',
  eventId: 'debug-existing',
  occurrenceKey: START.toISOString(),
  title: 'Planning review',
  start: START.toISOString(),
  end: set(START, { hours: 11 }).toISOString(),
  allDay: false,
  isCancelled: false,
  isReadOnly: false,
  description: 'Walk through the roadmap and agree on owners.',
  location: 'Room 4',
  conferenceUrl: 'https://meet.google.com/abc-defg-hij',
  conferenceProvider: 'google_meet',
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
    attendee('you@example.com', { isOrganizer: true, isSelf: true }),
    attendee('alex@example.com'),
    attendee('sam@example.com', { responseStatus: 'needs_action' }),
  ],
  organizerEmail: 'you@example.com',
  sourceCalendarIds: [CALENDAR.id],
  calendarId: CALENDAR.id,
  calendar: CALENDAR,
  visibleCalendars: [CALENDAR],
};

const GUEST_COPY: CalendarEvent = {
  ...EXISTING,
  id: 'debug-guest-copy',
  eventId: 'debug-guest-copy',
  title: 'Partner sync',
  viewerCan: {
    editDetails: false,
    inviteGuests: false,
    removeGuests: false,
    setGuestPolicy: false,
    rsvp: true,
    organize: false,
  },
  organizerEmail: 'alex@example.com',
  attendees: [
    attendee('alex@example.com', { isOrganizer: true }),
    attendee('you@example.com', { isSelf: true }),
    attendee('sam@example.com'),
  ],
};

const FILLED: Partial<EventEditorInitialValues> = {
  title: 'Design review',
  guests: 'alex@example.com, sam@example.com',
  location: 'Room 4',
  description: 'Agenda: review the launch plan.',
  conference: 'macro',
};

const DRAFTS: Record<Variant, DebugDraft> = {
  empty: {},
  filled: { values: FILLED },
  existing: { event: EXISTING },
  'guest copy': { event: GUEST_COPY },
  error: {
    values: {
      ...FILLED,
      // Ends before it starts.
      end: format(set(START, { hours: 9 }), DATETIME_VALUE),
    },
    saveError: 'Could not save the event. Try again.',
  },
  'multi-day': {
    values: {
      ...FILLED,
      title: 'Offsite',
      start: format(WEDNESDAY, DATETIME_VALUE),
      end: format(set(addDays(WEDNESDAY, 1), { hours: 11 }), DATETIME_VALUE),
    },
  },
  'all-day multi-day': {
    values: {
      ...FILLED,
      title: 'Conference',
      allDay: true,
      start: format(WEDNESDAY, DATE_VALUE),
      // All-day ends are inclusive in the form: Wednesday to Friday.
      end: format(addDays(WEDNESDAY, 2), DATE_VALUE),
    },
  },
};

/** A local draft over the real editor's options and permissions, never saved. */
function createDebugComposer(draft: DebugDraft) {
  const [submits, setSubmits] = createSignal(0);
  const editor = useEventEditor({
    event: () => draft.event,
    macroCallsEnabled: () => true,
    guestInvitesEnabled: () => true,
    onSaved: () => {},
  });
  const isEdit = draft.event !== undefined;
  const initial: EventEditorInitialValues = draft.event
    ? calendarEventToEditorInitialValues(draft.event)
    : {
        ...defaultEditorInitialValues(START),
        start: format(START, DATETIME_VALUE),
        end: format(set(START, { minutes: 30 }), DATETIME_VALUE),
        ...draft.values,
      };
  const { model } = createCalendarComposerSetup(
    {
      form: {
        initialValue: initial,
        isEdit,
        conferenceIsDefault: !isEdit && !draft.values?.conference,
        calendarOptions: editor.calendarOptions,
        guestOptions: editor.guestOptions,
        macroCallsEnabled: () => true,
      },
    },
    (controller) => ({
      pending: false,
      isEdit,
      existingConference: draft.event?.conferenceUrl
        ? { url: draft.event.conferenceUrl }
        : undefined,
      initialMetadata: {
        visibility: draft.event?.visibility,
        transparency: draft.event?.transparency,
      },
      get disabledFields() {
        return editor.disabledFields();
      },
      get organizer() {
        const event = draft.event;
        if (!event) {
          const email = controller.selectedCalendarOption()?.accountLabel;
          return email ? { email } : undefined;
        }
        return event.organizerEmail
          ? { email: event.organizerEmail }
          : undefined;
      },
      attendees: draft.event?.attendees,
      get addOnlyGuests() {
        return editor.addOnlyGuests();
      },
      get guestsReadOnlyReason() {
        return editor.guestsReadOnlyReason();
      },
      get guestListHidden() {
        return editor.guestListHidden();
      },
      get guestPolicyEditable() {
        return editor.guestPolicyEditable();
      },
      get detailsReadOnlyReason() {
        return editor.detailsReadOnlyReason();
      },
      showRecurringEditNotice: false,
      onSubmit: () => setSubmits((count) => count + 1),
    })
  );
  return { model, submits };
}

/** One variant: its row at rest and open, over one draft. */
function Pair(props: {
  row: string;
  variant: Variant;
  part: (open: boolean, draft: DebugDraft) => JSX.Element;
}) {
  const draft = DRAFTS[props.variant];
  const { model, submits } = createDebugComposer(draft);
  return (
    <div class="flex flex-col gap-2">
      <p class="text-xs text-ink-extra-muted">
        {props.row} · {props.variant}
        {submits() ? ` · submitted ${submits()}× (not saved)` : ''}
      </p>
      <EventComposer.Root
        model={model}
        class="grid grid-cols-2 items-start gap-10"
      >
        <div class="w-105 min-w-0">{props.part(false, draft)}</div>
        <div class="w-105 min-w-0">{props.part(true, draft)}</div>
      </EventComposer.Root>
    </div>
  );
}

/** The custom repeat dialog's body in place, in the dialog's surface. */
function CustomRepeatOpen() {
  const model = useCalendarComposer();
  return (
    <div class="elevated-surface w-120 max-w-full">
      <CustomRecurrencePanel
        value={model.controller.customConfig()}
        start={model.controller.startForRecurrence()}
        allDay={model.state().allDay}
        title={<p class="text-lg font-semibold">Custom repeat</p>}
        onChange={() => {}}
        onClose={() => {}}
      />
    </div>
  );
}

const JOIN_CALL = {
  kind: 'google_meet' as const,
  url: 'https://meet.google.com/abc-defg-hij',
};

/**
 * A saved event's read-only call row, as the details card shows it to its
 * organizer or a guest: Join is secondary until 10 minutes before the start,
 * then primary until the end.
 */
function JoinPair(props: { viewer: string; accountEmail: string }) {
  const now = new Date();
  return (
    <div class="flex flex-col gap-2">
      <p class="text-xs text-ink-extra-muted">
        Join · {props.viewer} · later (left), starting soon or under way (right)
      </p>
      <div class="grid grid-cols-2 items-start gap-10">
        <div class="w-105 min-w-0">
          <ComposerRow icon={<CallMark kind={JOIN_CALL.kind} />}>
            <CalendarCallSummary
              choice={JOIN_CALL.kind}
              call={JOIN_CALL}
              start={START.toISOString()}
              end={set(START, { hours: 11 }).toISOString()}
              accountEmail={props.accountEmail}
            />
          </ComposerRow>
        </div>
        <div class="w-105 min-w-0">
          <ComposerRow icon={<CallMark kind={JOIN_CALL.kind} />}>
            <CalendarCallSummary
              choice={JOIN_CALL.kind}
              call={JOIN_CALL}
              start={addMinutes(now, 5).toISOString()}
              end={addMinutes(now, 65).toISOString()}
              accountEmail={props.accountEmail}
            />
          </ComposerRow>
        </div>
      </div>
    </div>
  );
}

/** The grid hover card's compact Join, for a Meet and a Macro call. */
function JoinPreviewPair() {
  return (
    <div class="flex flex-col gap-2">
      <p class="text-xs text-ink-extra-muted">
        Join · event hover preview · Google Meet (left), Macro call (right)
      </p>
      <div class="grid grid-cols-2 items-start gap-10">
        <div class="w-105 min-w-0">
          <CallJoinPreview call={JOIN_CALL} />
        </div>
        <div class="w-105 min-w-0">
          <CallJoinPreview
            call={{ kind: 'macro', url: 'https://macro.com/meet/debug' }}
          />
        </div>
      </div>
    </div>
  );
}

/** The whole composer from the parts, in the desktop card's surface. */
function Assembled(props: {
  label: string;
  variant: Variant;
  resolveAppLink: ReturnType<typeof useMacroMentionLinkResolver>;
}) {
  const draft = DRAFTS[props.variant];
  const { model, submits } = createDebugComposer(draft);
  return (
    <div class="flex flex-col gap-2">
      <p class="text-xs text-ink-extra-muted">
        Composer · {props.label}
        {submits() ? ` · submitted ${submits()}× (not saved)` : ''}
      </p>
      <Layer depth={3}>
        <div class="portal-scope menu-surface flex w-119 flex-col rounded-3xl">
          <EventComposer.Root model={model}>
            <div class="flex flex-col gap-2 px-6 pt-4 pb-3">
              <div class="flex flex-col gap-1">
                <EventComposer.Title autofocus={false} />
                <EventComposer.Kind />
              </div>
              <div class="flex flex-col gap-2">
                <EventComposer.When />
                <EventComposer.Description
                  resolveAppLink={props.resolveAppLink}
                />
                <EventComposer.Guests />
                <EventComposer.Call />
                <EventComposer.Location />
                <EventComposer.Calendar />
              </div>
              <EventComposer.Notices />
            </div>
            <EventComposer.Footer
              onCancel={() => {}}
              saveError={draft.saveError}
            />
          </EventComposer.Root>
        </div>
      </Layer>
    </div>
  );
}

/**
 * A phone sheet's scroller at a phone's width, in the drawer's opaque fill
 * (`bg-menu`, as `MobileDrawer` paints it). It fits its content; the whole
 * composer stops at the drawer's 92% detent on a 390×844 phone and scrolls.
 */
function PhoneSheet(
  props: ParentProps<{
    label: string;
    submits: number;
    tall?: boolean;
    ref: (element: HTMLDivElement) => void;
  }>
) {
  return (
    <div class="flex flex-col gap-2">
      <p class="text-xs text-ink-extra-muted">
        {props.label}
        {props.submits ? ` · submitted ${props.submits}× (not saved)` : ''}
      </p>
      <div
        ref={props.ref}
        class="relative w-97.5 overflow-y-auto rounded-3xl bg-menu py-4"
        classList={{ 'max-h-[calc(844px*0.92)]': props.tall }}
      >
        {props.children}
      </div>
    </div>
  );
}

/** One phone group at rest and open, each over its own draft. */
function PhonePair(props: {
  row: string;
  variant: Variant;
  part: (open: boolean, scroller: () => HTMLElement | undefined) => JSX.Element;
}) {
  const half = (open: boolean) => {
    const { model, submits } = createDebugComposer(DRAFTS[props.variant]);
    const [scroller, setScroller] = createSignal<HTMLElement>();
    return (
      <PhoneSheet
        label={`Phone · ${props.row} · ${props.variant} · ${open ? 'open' : 'rest'}`}
        submits={submits()}
        ref={setScroller}
      >
        <EventComposer.Root model={model}>
          <PhoneComposerMenuRoot scrollElement={scroller}>
            <div class="flex flex-col gap-4 px-5">
              {props.part(open, scroller)}
            </div>
          </PhoneComposerMenuRoot>
        </EventComposer.Root>
      </PhoneSheet>
    );
  };
  return (
    <div class="flex flex-wrap items-start gap-10">
      {half(false)}
      {half(true)}
    </div>
  );
}

/** The whole phone composer, its footer at the sheet's end. */
function PhoneAssembled(props: {
  label: string;
  variant: Variant;
  resolveAppLink: ReturnType<typeof useMacroMentionLinkResolver>;
}) {
  const draft = DRAFTS[props.variant];
  const { model, submits } = createDebugComposer(draft);
  const [scroller, setScroller] = createSignal<HTMLElement>();
  return (
    <PhoneSheet
      label={`Phone composer · ${props.label}`}
      submits={submits()}
      tall
      ref={setScroller}
    >
      <EventComposer.Root model={model} class="min-h-full">
        <MobileComposer
          scrollElement={scroller}
          saveError={draft.saveError}
          resolveAppLink={props.resolveAppLink}
        />
      </EventComposer.Root>
    </PhoneSheet>
  );
}

/** Applies the touch sizes and shapes to the whole page while on. */
function TouchToggle() {
  const root = document.documentElement;
  const initial = root.dataset.touchDevice;
  const [touch, setTouch] = createSignal(initial === 'true');
  onCleanup(() => {
    if (initial === undefined) delete root.dataset.touchDevice;
    else root.dataset.touchDevice = initial;
  });
  return (
    <Button
      variant="secondary"
      size="sm"
      aria-pressed={touch()}
      onClick={() => {
        const next = !touch();
        setTouch(next);
        root.dataset.touchDevice = String(next);
      }}
    >
      Touch styles
    </Button>
  );
}

export default function CalendarComposerDebug() {
  const resolveAppLink = useMacroMentionLinkResolver();
  const rows: {
    row: string;
    variants: Variant[];
    part: (open: boolean, draft: DebugDraft) => JSX.Element;
  }[] = [
    {
      row: 'Title',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: () => <EventComposer.Title autofocus={false} />,
    },
    {
      row: 'Kind',
      variants: ['empty', 'existing', 'guest copy'],
      part: () => <EventComposer.Kind />,
    },
    {
      row: 'When',
      variants: [
        'empty',
        'filled',
        'existing',
        'guest copy',
        'error',
        'multi-day',
        'all-day multi-day',
      ],
      part: (open) => <EventComposer.When defaultOpen={open} />,
    },
    {
      row: 'Custom repeat',
      variants: ['empty', 'existing'],
      part: (open) => (open ? <CustomRepeatOpen /> : <ComposerRecurrence />),
    },
    {
      row: 'Guests',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: (open) => <EventComposer.Guests defaultOpen={open} />,
    },
    {
      row: 'Call',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: (open) => (
        <div class={open ? 'pb-44' : undefined}>
          <EventComposer.Call defaultOpen={open} />
        </div>
      ),
    },
    {
      row: 'Location',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: (open) => <EventComposer.Location defaultOpen={open} />,
    },
    {
      row: 'Description',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: (open) => (
        <EventComposer.Description
          defaultOpen={open}
          resolveAppLink={resolveAppLink}
        />
      ),
    },
    {
      row: 'Calendar',
      variants: ['empty', 'existing', 'guest copy'],
      part: (open) => <EventComposer.Calendar defaultOpen={open} />,
    },
    {
      row: 'Notices',
      variants: ['empty', 'existing', 'guest copy'],
      part: () => <EventComposer.Notices />,
    },
    {
      row: 'Footer',
      variants: ['empty', 'existing', 'error'],
      part: (_open, draft) => (
        <EventComposer.Footer onCancel={() => {}} saveError={draft.saveError} />
      ),
    },
  ];
  const phoneRows: {
    row: string;
    variants: Variant[];
    part: (
      open: boolean,
      scroller: () => HTMLElement | undefined
    ) => JSX.Element;
  }[] = [
    {
      row: 'When',
      variants: ['empty', 'existing', 'error', 'all-day multi-day'],
      part: (open, scroller) => (
        <PhoneDateGroup scrollElement={scroller} defaultOpen={open} />
      ),
    },
    {
      row: 'Guests',
      variants: ['empty', 'filled', 'existing', 'guest copy'],
      part: (open) => <PhoneGuestsGroup defaultOpen={open} />,
    },
    {
      row: 'Calendar',
      variants: ['empty', 'existing'],
      part: (open) => (
        <SheetGroup>
          <PhoneCalendarGroup defaultOpen={open} />
        </SheetGroup>
      ),
    },
  ];
  return (
    <div class="h-full overflow-y-auto bg-panel text-ink">
      <div class="flex flex-col gap-10 p-8">
        <div>
          <TouchToggle />
        </div>
        <For each={rows}>
          {(row) => (
            <section class="flex flex-col gap-6">
              <For each={row.variants}>
                {(variant) => (
                  <Pair row={row.row} variant={variant} part={row.part} />
                )}
              </For>
            </section>
          )}
        </For>
        <section class="flex flex-col gap-6">
          <JoinPair viewer="organizer" accountEmail="you@example.com" />
          <JoinPair viewer="guest (read-only)" accountEmail="you@example.com" />
          <JoinPreviewPair />
        </section>
        <section class="flex flex-wrap items-start gap-10">
          <Assembled
            label="new event"
            variant="empty"
            resolveAppLink={resolveAppLink}
          />
          <Assembled
            label="existing event"
            variant="existing"
            resolveAppLink={resolveAppLink}
          />
          <Assembled
            label="multi-day event"
            variant="multi-day"
            resolveAppLink={resolveAppLink}
          />
          <Assembled
            label="all-day multi-day event"
            variant="all-day multi-day"
            resolveAppLink={resolveAppLink}
          />
        </section>
        <For each={phoneRows}>
          {(row) => (
            <section class="flex flex-col gap-6">
              <For each={row.variants}>
                {(variant) => (
                  <PhonePair row={row.row} variant={variant} part={row.part} />
                )}
              </For>
            </section>
          )}
        </For>
        <section class="flex flex-wrap items-start gap-10">
          <PhoneAssembled
            label="new event"
            variant="empty"
            resolveAppLink={resolveAppLink}
          />
          <PhoneAssembled
            label="existing event"
            variant="existing"
            resolveAppLink={resolveAppLink}
          />
          <PhoneAssembled
            label="guest copy"
            variant="guest copy"
            resolveAppLink={resolveAppLink}
          />
        </section>
      </div>
    </div>
  );
}

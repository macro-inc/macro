import { useCalendarFocus } from '@app/features/calendar-view/calendar-focus-target';
import { beginInteraction } from '@app/observability/flow';
import { createAssertedContextProvider } from '@core/context/createContext';
import { parseLocalDate } from '@core/util/local-date';
import { Telemetry } from '@macro-inc/observability';
import {
  type CalendarOccurrenceMove,
  type CalendarOccurrenceRef,
  createdCalendarEventId,
  createdCalendarOccurrence,
  isCalendarEventCreating,
  isCalendarOccurrenceMoving,
  onCalendarOccurrenceMoved,
} from '@queries/calendar/graphql/mutations';
import {
  subscribeToTeamCalendarReset,
  subscribeToTeamOutOfOfficeAnswers,
} from '@queries/calendar/team-cache';
import {
  batch,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  type ParentProps,
} from 'solid-js';
import type { CalendarDateRange } from '../context/calendar-navigation-context';
import { useCalendarSources } from '../hooks/use-calendar-sources';
import {
  teamOooSourceOwnerId,
  useTeamOooMemberSelection,
} from '../hooks/use-team-ooo';
import { createTeamCardReopen } from '../primitives/create-team-card-reopen';
import {
  type CalendarEvent,
  type CalendarPeriodView,
  type CalendarTimeFormat,
  type CalendarWeekStart,
  isCalendarEventVisible,
  mapCalendarOccurrence,
} from '../types';
import { useCalendarPreferences } from '../utils/preferences';

interface CalendarDisplaySettings {
  readonly periodView: CalendarPeriodView;
  readonly showWeekends: boolean;
  readonly weekStartsOn: CalendarWeekStart;
  readonly timeFormat: CalendarTimeFormat;
}

/**
 * Reports the event the open details name. A selection that lands on what
 * replaced it also names the occurrence it landed on, which a moved event
 * changes: a link's locator for the one it replaced no longer leads to it.
 * A landing that followed a move made in another tab or on another device
 * says so, since nobody may be looking at it.
 */
type FocusedEventIdChange = (
  eventId: string | undefined,
  landedOccurrenceKey?: string,
  movedElsewhere?: true
) => void;

type CalendarViewContextProps = ParentProps<{
  periodView?: CalendarPeriodView;
  focusedEventId?: string;
  onPeriodViewChange?: (periodView: CalendarPeriodView) => void;
  onFocusedEventIdChange?: FocusedEventIdChange;
}>;

export function createCalendarEventSelection(
  onFocusedEventIdChange?: FocusedEventIdChange
) {
  const [event, setEvent] = createSignal<CalendarEvent>();
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const [origin, setOrigin] = createSignal<'grid' | 'agenda'>('grid');
  // The occurrence a move answered while these details were open put in
  // place of the selected one. It belongs to this selection alone, so a
  // later selection never follows an older move.
  const [following, setFollowing] = createSignal<CalendarOccurrenceRef>();
  // The occurrence these details followed to after a move made elsewhere.
  // Its chip can mount after the landing, which is still nobody's choice.
  const [followedElsewhere, setFollowedElsewhere] = createSignal<string>();
  // Names each choice of an event. Following what replaced it, or choosing
  // the open occurrence again, keeps it, so the details stay mounted with
  // whatever they have open.
  const [key, setKey] = createSignal<number>();
  // Increments only when the viewer opens details from the keyboard; aims,
  // mouse clicks, and background refreshes leave it unset or unchanged.
  const [focusRequest, setFocusRequest] = createSignal(0);
  let choices = 0;
  let focusRequests = 0;

  const close = (notify = true) => {
    const hadSelection = event() !== undefined || anchor() !== undefined;
    batch(() => {
      setKey(undefined);
      setFocusRequest(0);
      setEvent(undefined);
      setAnchor(undefined);
      setFollowing(undefined);
      setFollowedElsewhere(undefined);
    });
    if (notify && hadSelection) onFocusedEventIdChange?.(undefined);
  };
  const place = (
    nextEvent: CalendarEvent,
    nextAnchor: HTMLElement,
    nextOrigin: 'grid' | 'agenda'
  ) => {
    setEvent(() => nextEvent);
    setAnchor(nextAnchor);
    setOrigin(nextOrigin);
  };
  const announce = (nextEvent: CalendarEvent) =>
    // Opaque team projections have no direct-event navigation capability,
    // and a local id the server never issued names no event to navigate to;
    // a created event is reported once it lands.
    onFocusedEventIdChange?.(
      nextEvent.teamProjection || isCalendarEventCreating(nextEvent.eventId)
        ? undefined
        : serverEventId(nextEvent.eventId)
    );
  const show = (
    nextEvent: CalendarEvent,
    nextAnchor: HTMLElement,
    nextOrigin: 'grid' | 'agenda' = 'grid'
  ) => {
    batch(() => place(nextEvent, nextAnchor, nextOrigin));
    announce(nextEvent);
  };
  const select = (
    nextEvent: CalendarEvent,
    nextAnchor: HTMLElement,
    nextOrigin: 'grid' | 'agenda' = 'grid',
    options?: { focus?: boolean }
  ) => {
    batch(() => {
      setFollowing(undefined);
      setFollowedElsewhere(undefined);
      if (key() === undefined || event()?.id !== nextEvent.id)
        setKey(++choices);
      setFocusRequest(options?.focus ? ++focusRequests : 0);
      place(nextEvent, nextAnchor, nextOrigin);
    });
    announce(nextEvent);
  };
  const refresh = (nextEvent: CalendarEvent) => {
    if (event()?.id === nextEvent.id) setEvent(nextEvent);
  };
  /**
   * Follows a move of the selected occurrence once the page draws its
   * replacement, and a later move of that replacement before then.
   */
  const follow = (move: CalendarOccurrenceMove) => {
    const startsHere = (ref: CalendarOccurrenceRef | undefined) =>
      ref?.eventId === move.from.eventId &&
      ref.occurrenceKey === move.from.occurrenceKey;
    if (startsHere(event()) || startsHere(following())) setFollowing(move.to);
  };
  /**
   * Moves the selection to what replaced it: a created event's server copy,
   * or the occurrence a move put in place of the selected one.
   */
  const land = (
    nextEvent: CalendarEvent,
    nextChip?: HTMLElement,
    remote?: true
  ) => {
    batch(() => {
      setEvent(() => nextEvent);
      setFollowing(undefined);
      setFollowedElsewhere(remote ? nextEvent.id : undefined);
      // A list selection stays on its row, as in `reanchor`.
      if (nextChip && origin() === 'grid') setAnchor(nextChip);
    });
    if (remote)
      onFocusedEventIdChange?.(
        nextEvent.eventId,
        nextEvent.occurrenceKey,
        remote
      );
    else onFocusedEventIdChange?.(nextEvent.eventId, nextEvent.occurrenceKey);
  };
  // A grid selection follows its chip when the grid replaces it. A list
  // selection stays on its row, so a chip mounting late never moves it. The
  // chip is the selected occurrence's, so a move it follows still holds.
  const reanchor = (nextEvent: CalendarEvent, nextAnchor: HTMLElement) => {
    if (origin() !== 'grid') return;
    const current = event();
    // The grid can still draw a landed create's local copy for the server's
    // copy the details already show.
    if (
      current &&
      createdCalendarEventId(nextEvent.eventId) === current.eventId
    )
      setAnchor(nextAnchor);
    else if (followedElsewhere() === nextEvent.id)
      batch(() => {
        setEvent(() => nextEvent);
        setAnchor(nextAnchor);
      });
    else show(nextEvent, nextAnchor);
  };

  return {
    anchor,
    close,
    event,
    focusRequest,
    follow,
    following,
    key,
    land,
    origin,
    reanchor,
    refresh,
    select,
  };
}

/** The id the server issued for `eventId`, a created event's local id or its own. */
function serverEventId(eventId: string): string {
  return createdCalendarEventId(eventId) ?? eventId;
}

type OccurrenceRef = Pick<CalendarEvent, 'id' | 'eventId' | 'occurrenceKey'>;

/** The one of `events` that stands for `selected`'s occurrence. */
function sameOccurrence<Shown extends OccurrenceRef>(
  selected: OccurrenceRef,
  events: readonly Shown[]
): Shown | undefined {
  return (
    events.find((event) => event.occurrenceKey === selected.occurrenceKey) ??
    (events.length === 1 ? events[0] : undefined)
  );
}

/**
 * The event a selected create became once it landed under the server's id:
 * the page's copy, or until the page's reads catch up, the server's copy from
 * the create's own answer.
 */
function landedEvent(
  selected: CalendarEvent,
  eventsById: ReadonlyMap<string, CalendarEvent>,
  answered: (localId: string) => CalendarEvent | undefined
): CalendarEvent | undefined {
  const serverId = createdCalendarEventId(selected.eventId);
  if (!serverId) return undefined;
  const onPage = [...eventsById.values()].filter(
    (event) => event.eventId === serverId
  );
  // The answer's copy is this occurrence, so it beats a lone page occurrence
  // of the same event on another date.
  return (
    onPage.find((event) => event.occurrenceKey === selected.occurrenceKey) ??
    answered(selected.eventId) ??
    sameOccurrence(selected, onPage)
  );
}

/**
 * The page's copy of the occurrence the selection follows a move to. Until
 * the page draws it, the selection stays on what the page draws.
 */
function followedEvent(
  following: CalendarOccurrenceRef | undefined,
  eventsById: ReadonlyMap<string, CalendarEvent>
): CalendarEvent | undefined {
  if (!following) return undefined;
  return [...eventsById.values()].find(
    (event) =>
      event.eventId === following.eventId &&
      event.occurrenceKey === following.occurrenceKey
  );
}

/**
 * Where a move made in another tab or on another device put a standalone
 * event: its one occurrence on the page, under the key its new start gives it.
 * Nothing here heard that move. A series' occurrences share its id, so none
 * stands for another.
 */
function movedElsewhere(
  selected: CalendarEvent,
  eventsById: ReadonlyMap<string, CalendarEvent>
): CalendarEvent | undefined {
  if (selected.teamProjection) return undefined;
  const [only, ...others] = [...eventsById.values()].filter(
    (event) => event.eventId === selected.eventId
  );
  if (!only || others.length > 0 || isSeries(selected) || isSeries(only))
    return undefined;
  return only;
}

function isSeries(event: CalendarEvent) {
  return event.recurrenceId !== undefined || event.recurrenceLines.length > 0;
}

/**
 * Records open details the page moved or closed with no action of the
 * person's, which nothing else would show.
 */
function recordPageOutcome(
  outcome: 'followed_elsewhere' | 'closed_gone',
  eventId: string
) {
  Telemetry.span('calendar.event.details.page_outcome', {
    attributes: {
      'calendar.details.outcome': outcome,
      'calendar.event.id': eventId,
    },
  }).end();
}

/**
 * The shown item for the selection, by id: its own, or the local copy of a
 * landed create whose details already show the server's.
 */
export function selectionOnPage<Shown extends OccurrenceRef>(
  selected: OccurrenceRef,
  eventsById: ReadonlyMap<string, Shown>
): Shown | undefined {
  return (
    eventsById.get(selected.id) ??
    sameOccurrence(
      selected,
      [...eventsById.values()].filter(
        (event) => createdCalendarEventId(event.eventId) === selected.eventId
      )
    )
  );
}

function occurrenceIntersectsRange(
  event: CalendarEvent,
  range: CalendarDateRange
) {
  const start = event.allDay
    ? parseLocalDate(event.start)?.getTime()
    : Date.parse(event.start);
  const end = event.allDay
    ? parseLocalDate(event.end)?.getTime()
    : Date.parse(event.end);
  if (
    start === undefined ||
    end === undefined ||
    !Number.isFinite(start) ||
    !Number.isFinite(end) ||
    end < start ||
    (event.allDay && end === start)
  )
    return false;
  return (
    start < range.end.getTime() &&
    (end > range.start.getTime() ||
      (start === end && start >= range.start.getTime()))
  );
}
export const [CalendarViewContextProvider, useCalendarView] =
  createAssertedContextProvider(
    'CalendarViewContext',
    (props: CalendarViewContextProps) => {
      const [preferences, setPreferences] = useCalendarPreferences();
      const { sources, sourceById, sourcesReady } = useCalendarSources();
      const teamMembers = useTeamOooMemberSelection();
      // Sources default to visible, so calendars discovered after a
      // preference was saved (or events whose calendar is still loading)
      // never silently disappear.
      const hiddenSourceIds = createMemo<ReadonlySet<string>>(
        () => new Set(preferences.hiddenSourceIds)
      );
      const isSourceVisible = (sourceId: string) => {
        const owner = teamOooSourceOwnerId(sourceId);
        if (owner !== undefined) return teamMembers.isMemberVisible(owner);
        return !hiddenSourceIds().has(sourceId);
      };

      const selection = createCalendarEventSelection(
        props.onFocusedEventIdChange
      );
      // Only a ready page's missing grid occurrence can revoke saved pin intent.
      const [invalidatedOccurrence, setInvalidatedOccurrence] = createSignal<
        CalendarOccurrenceRef | undefined
      >();
      const calendarFocus = useCalendarFocus();
      const teamCards = createTeamCardReopen({
        selected: selection.event,
        close: selection.close,
        focus: calendarFocus,
        sources: {
          subscribeToReset: subscribeToTeamCalendarReset,
          subscribeToAnswers: subscribeToTeamOutOfOfficeAnswers,
        },
      });
      // A selection made while a row waits for its chip wins over that row.
      const selectEvent: typeof selection.select = (...args) => {
        // Ends one paint after the details open; a flow they mount joins it.
        const interaction = beginInteraction('calendar.event.open', {
          attributes: { 'calendar.event.origin': args[2] ?? 'grid' },
        });
        try {
          calendarFocus.cancelOccurrence();
          teamCards.forget();
          selection.select(...args);
        } finally {
          interaction.end();
        }
      };
      onCleanup(
        onCalendarOccurrenceMoved((move) => {
          if (move) selection.follow(move);
        })
      );
      // Preferences are shared across providers; track only this route's period
      // so two mounted calendars never overwrite each other in a loop.
      createEffect(
        on(
          () => props.periodView,
          (periodView) => {
            if (periodView) setPreferences('periodView', periodView);
          }
        )
      );
      createEffect(
        on(
          () => props.focusedEventId,
          (focusedEventId, previousEventId) => {
            const selectedEvent = selection.event();
            if (
              previousEventId !== undefined &&
              focusedEventId !== previousEventId &&
              selectedEvent &&
              !selectedEvent.teamProjection &&
              !isCalendarEventCreating(selectedEvent.eventId) &&
              serverEventId(selectedEvent.eventId) !== focusedEventId
            ) {
              selection.close(false);
            }
          }
        )
      );
      const displaySettings: CalendarDisplaySettings = {
        get periodView() {
          return props.periodView ?? preferences.periodView;
        },
        get showWeekends() {
          return preferences.showWeekends;
        },
        get weekStartsOn() {
          return preferences.weekStartsOn;
        },
        get timeFormat() {
          return preferences.timeFormat;
        },
      };

      const closeEventDetails = () => {
        teamCards.forget();
        selection.close();
      };
      const answeredEvent = (localId: string) => {
        const item = createdCalendarOccurrence(localId);
        return (
          item &&
          mapCalendarOccurrence(item, {
            sourceById: sourceById(),
            isSourceVisible,
          })
        );
      };

      const refreshSelectedEventFromPage = (
        eventsById: ReadonlyMap<string, CalendarEvent>,
        rangeIsCurrent: boolean,
        chipFor?: (id: string) => HTMLElement | undefined,
        currentRange?: CalendarDateRange
      ) => {
        const selected = selection.event();
        if (!selected) return;
        const landed =
          landedEvent(selected, eventsById, answeredEvent) ??
          followedEvent(selection.following(), eventsById);
        const event = landed ? undefined : eventsById.get(selected.id);
        // Only a current page can say where the event went, as only one
        // can say it is gone; a list reads its own, possibly newer, copy.
        const moved =
          landed || event || !rangeIsCurrent || selection.origin() !== 'grid'
            ? undefined
            : movedElsewhere(selected, eventsById);
        const landOn = (next: CalendarEvent, remote?: true) => {
          const visible = isCalendarEventVisible(next, isSourceVisible);
          if (visible) selection.land(next, chipFor?.(next.id), remote);
          else closeEventDetails();
          return visible;
        };
        if (landed) {
          landOn(landed);
        } else if (event) {
          if (isCalendarEventVisible(event, isSourceVisible))
            selection.refresh(event);
          else closeEventDetails();
        } else if (
          isCalendarEventCreating(selected.eventId) ||
          isCalendarOccurrenceMoving(
            selected.eventId,
            selected.occurrenceKey
          ) ||
          selectionOnPage(selected, eventsById)
        ) {
          // The server's copy replaces a created event's local one; its
          // details stay open until the server's id is known, and then
          // until the page draws the server's copy. A moved occurrence's
          // stay open until the move's answer names what replaced it.
          return;
        } else if (moved) {
          if (landOn(moved, true))
            recordPageOutcome('followed_elsewhere', moved.eventId);
        } else if (
          (rangeIsCurrent || selected.teamProjection) &&
          selection.origin() === 'grid'
        ) {
          // Agenda selections can be outside the visible grid's date range.
          // A team projection shortcut is not authoritative about its source.
          if (
            rangeIsCurrent &&
            !selected.teamProjection &&
            currentRange &&
            occurrenceIntersectsRange(selected, currentRange) &&
            isCalendarEventVisible(selected, isSourceVisible)
          ) {
            setInvalidatedOccurrence({
              eventId: selected.eventId,
              occurrenceKey: selected.occurrenceKey,
            });
            recordPageOutcome('closed_gone', selected.eventId);
          }
          closeEventDetails();
        }
      };

      const setSourcesVisibility = (
        sourceIds: readonly string[],
        visible: boolean
      ) => {
        const hidden = new Set(preferences.hiddenSourceIds);
        const owners = sourceIds
          .map(teamOooSourceOwnerId)
          .filter((id) => id !== undefined);
        let changed = teamMembers.setMembersVisible(owners, visible);
        let hiddenChanged = false;
        for (const sourceId of sourceIds) {
          if (teamOooSourceOwnerId(sourceId) !== undefined) continue;
          if (visible) hiddenChanged = hidden.delete(sourceId) || hiddenChanged;
          else if (!hidden.has(sourceId)) {
            hidden.add(sourceId);
            hiddenChanged = true;
          }
        }
        changed = hiddenChanged || changed;
        if (!changed) return;
        if (hiddenChanged) setPreferences('hiddenSourceIds', [...hidden]);
        if (!visible) closeHiddenEventDetails();
      };
      const closeHiddenEventDetails = () => {
        const selected = selection.event();
        if (selected && !isCalendarEventVisible(selected, isSourceVisible))
          closeEventDetails();
      };
      const setSourceVisibility = (sourceId: string, visible: boolean) =>
        setSourcesVisibility([sourceId], visible);
      // As with unchecking a teammate, only a choice that drops someone
      // closes the card: one opened from the list while the overlay is off
      // counts as hidden, and adding teammates must leave it open.
      const dropsTeammate = (next: ReadonlySet<string>) =>
        [...teamMembers.selectedMemberIds()].some((id) => !next.has(id));

      return {
        displaySettings,
        sources,
        sourceById,
        sourcesReady,
        hiddenSourceIds,
        teamOooMembers: teamMembers.members,
        teamOooMemberIds: teamMembers.selectedMemberIds,
        teamOooDefaultMemberIds: teamMembers.defaultMemberIds,
        setTeamOooMembers: (ownerIds: readonly string[]) => {
          const drops = dropsTeammate(new Set(ownerIds));
          teamMembers.setMembers(ownerIds);
          if (drops) closeHiddenEventDetails();
        },
        resetTeamOooMembers: () => {
          const drops = dropsTeammate(teamMembers.defaultMemberIds());
          teamMembers.resetMembers();
          if (drops) closeHiddenEventDetails();
        },
        isSourceVisible,
        setSourceVisibility,
        setSourcesVisibility,
        selectedEvent: selection.event,
        selectedEventKey: selection.key,
        selectedEventFocusRequest: selection.focusRequest,
        invalidatedOccurrence,
        selectedEventAnchor: selection.anchor,
        setPeriodView: (periodView: CalendarPeriodView) => {
          setPreferences('periodView', periodView);
          props.onPeriodViewChange?.(periodView);
        },
        setShowWeekends: (showWeekends: boolean) =>
          setPreferences('showWeekends', showWeekends),
        setWeekStartsOn: (weekStartsOn: CalendarWeekStart) =>
          setPreferences('weekStartsOn', weekStartsOn),
        setTimeFormat: (timeFormat: CalendarTimeFormat) =>
          setPreferences('timeFormat', timeFormat),
        closeEventDetails,
        selectEvent,
        reanchorSelectedEvent: selection.reanchor,
        refreshSelectedEvent: selection.refresh,
        refreshSelectedEventFromPage,
      };
    }
  );

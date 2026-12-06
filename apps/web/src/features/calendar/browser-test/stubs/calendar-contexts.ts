import {
  subscribeToTeamCalendarReset,
  subscribeToTeamOutOfOfficeAnswers,
} from '@queries/calendar/team-cache';
import { createRoot, createSignal } from 'solid-js';
import type {
  CalendarFocusOccurrence,
  CalendarFocusTarget,
} from '../../../calendar-view/calendar-focus-target';
import { createTeamCardReopen } from '../../primitives/create-team-card-reopen';
import type { CalendarEvent } from '../../types';

// One mounted calendar's contexts, reduced to what a sidebar list drives:
// the page it asks for, the event it opens, and the occurrence a reopened
// card asks to open, with the view context's own reopening of a teammate's
// card the team data lease closed.
const [selectedEvent, setSelectedEvent] = createSignal<CalendarEvent>();
const [selectedAnchor, setSelectedAnchor] = createSignal<HTMLElement>();
const [pendingTarget, setPendingTarget] = createSignal<CalendarFocusTarget>();
let nextRequestId = -1;
const focus = {
  pendingTarget,
  consume: (requestId: number) => {
    if (pendingTarget()?.requestId === requestId) setPendingTarget(undefined);
  },
  cancelOccurrence: () => setPendingTarget(undefined),
  focusOccurrence: (occurrence: CalendarFocusOccurrence) =>
    setPendingTarget({
      ...occurrence,
      requestId: nextRequestId--,
      requestedAt: Date.now(),
    }),
};
const close = () => {
  setSelectedEvent(undefined);
  setSelectedAnchor(undefined);
};
const teamCards = createRoot(() =>
  createTeamCardReopen({
    selected: selectedEvent,
    close,
    focus,
    sources: {
      subscribeToReset: subscribeToTeamCalendarReset,
      subscribeToAnswers: subscribeToTeamOutOfOfficeAnswers,
    },
  })
);

export function useCalendarPager() {
  return { gotoDate: () => {}, activeDateInfo: () => undefined };
}
// What a page adds to the navigation context, such as the range it shows.
let pageNavigation: Record<string, unknown> = {};
export function provideCalendarNavigation(navigation: Record<string, unknown>) {
  pageNavigation = navigation;
}
export function useCalendarNavigation() {
  return {
    gotoDate: () => {},
    periodView: () => 'timeGridWeek',
    changeView: () => {},
    visibleRange: () => undefined,
    ...pageNavigation,
  };
}
// What a page that mounts a whole sidebar adds to the view context, such as
// whose time off it shows.
let pageView: Record<string, unknown> = {};
export function provideCalendarView(view: Record<string, unknown>) {
  pageView = view;
}
export function useCalendarView() {
  return {
    selectedEvent,
    selectedEventAnchor: selectedAnchor,
    selectEvent: (event: CalendarEvent, anchor: HTMLElement) => {
      focus.cancelOccurrence();
      teamCards.forget();
      setSelectedEvent(event);
      setSelectedAnchor(anchor);
    },
    closeEventDetails: () => {
      teamCards.forget();
      close();
    },
    isSourceVisible: () => false,
    setSourceVisibility: () => {},
    setSourcesVisibility: () => {},
    sources: () => [],
    displaySettings: { weekStartsOn: 0 },
    ...pageView,
  };
}
export function useCalendarFocus() {
  return focus;
}

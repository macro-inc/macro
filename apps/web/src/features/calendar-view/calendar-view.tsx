import { CalendarViewContextProvider } from '@app/features/calendar/components/CalendarViewContext';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { isCalendarRangeSupported } from '@app/features/calendar/utils/calendar-supported-range';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import {
  createSearchParams,
  useNavigate,
  useParams,
} from '@app/lib/split-router';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { markNotificationsForEntityAsRead } from '@notifications/notification-helpers';
import { useCalendarOccurrencesQuery } from '@queries/calendar/occurrences';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  createEffect,
  createMemo,
  type JSX,
  on,
  onCleanup,
  onMount,
} from 'solid-js';
import {
  type CalendarDateTarget,
  CalendarFocusContextProvider,
} from './calendar-focus-target';
import { createCalendarFocusTarget } from './calendar-target';
import { createCalendarTargetAim } from './calendar-target-request';
import { calendarSearch, calendarSearchTarget } from './calendar-url';
import { Workspace } from './components/Workspace';
import { CALENDAR_VIEW_ID, type CalendarViewTarget } from './types';

function nonEmpty(value: unknown): string | undefined {
  return typeof value === 'string' && value.length > 0 ? value : undefined;
}

export type CalendarViewProps = {
  /** The route this view is mounted under; period changes navigate within it. */
  route: { id: string };
  /** A new value re-aims at the URL's event without a navigation. */
  refocus?: Accessor<unknown>;
  headerLeading?: JSX.Element;
};

/** Route-backed Calendar view, hosted by its own route or inline under another. */
export function CalendarView(props: CalendarViewProps) {
  const userId = useUserId();
  const analytics = useAnalytics();
  const notificationSource = useGlobalNotificationSource();
  const panel = useSplitPanelOrThrow();
  const navigate = useNavigate();
  const routeParams = useParams<{ period: CalendarPeriodView }>();
  const [search, setSearch] = createSearchParams(calendarSearch);
  const routeTarget = createMemo(
    () => calendarSearchTarget(search),
    undefined,
    {
      equals: deepEqual,
    }
  );
  const contentTarget = createMemo<CalendarViewTarget>(() => {
    const content = panel.handle.content();
    if (content.type !== 'component' || content.id !== CALENDAR_VIEW_ID) {
      return {};
    }
    return (content.params ?? {}) as CalendarViewTarget;
  });
  const initialContentTarget = contentTarget();
  const initialAim: CalendarViewTarget = nonEmpty(initialContentTarget.eventId)
    ? initialContentTarget
    : routeTarget();
  const aim = createCalendarTargetAim({ initial: initialAim });
  const targetRequest = aim.target;
  let initializedTargetSync = false;
  let locallyWrittenEventId: string | null = null;
  // The event an aim is paging toward. Paging closes open details, and that
  // transient close, like the landing itself, must not rewrite the URL the aim
  // came from: its locator is what makes a repeat request the same destination.
  let aimingEventId = nonEmpty(initialAim.eventId);
  const aimAt = (target: CalendarViewTarget) => {
    aimingEventId = nonEmpty(target.eventId);
    aim.aimAt(target);
  };
  // A period change closes the selected event in the pager. Home keeps the
  // event in search, so re-aim after the new period is committed to reopen it.
  createEffect(
    on(
      () => routeParams.period,
      (period, previousPeriod) => {
        if (
          !panel.isInlinePreview ||
          previousPeriod === undefined ||
          period === previousPeriod
        ) {
          return;
        }
        let cancelled = false;
        // The pager closes its selection after it changes the route. Re-aim
        // after that synchronous close, not at the old chip before it closes.
        queueMicrotask(() => {
          if (cancelled || routeParams.period !== period) return;
          const target = routeTarget();
          if (target.eventId) aimAt(target);
        });
        onCleanup(() => {
          cancelled = true;
        });
      }
    )
  );
  createEffect(
    on(
      () => props.refocus?.(),
      () => {
        const target = routeTarget();
        if (target.eventId) aimAt(target);
      },
      { defer: true }
    )
  );
  createEffect(
    on(
      targetRequest,
      (request) => {
        // An aim that resolves to nothing will never land.
        if (!request) aimingEventId = undefined;
      },
      { defer: true }
    )
  );

  createEffect(
    on(
      [routeTarget, () => contentTarget().focusRequestId],
      ([target, focusRequestId], previous) => {
        if (!initializedTargetSync) {
          initializedTargetSync = true;
          return;
        }
        const previousFocusRequestId = previous?.[1];
        if (
          focusRequestId !== undefined &&
          focusRequestId !== previousFocusRequestId
        ) {
          aimAt(contentTarget());
          return;
        }
        if (target === previous?.[0]) return;
        if (locallyWrittenEventId === (target.eventId ?? '')) {
          locallyWrittenEventId = null;
          return;
        }
        aimAt(target.eventId ? target : {});
      }
    )
  );

  const occurrencesQuery = useCalendarOccurrencesQuery(
    () => ({ userId: userId(), range: targetRequest()?.range }),
    () => {
      const request = targetRequest();
      return {
        enabled:
          request !== undefined && isCalendarRangeSupported(request.range),
        refetchOnWindowFocus: false,
      };
    }
  );
  usePending('calendar.target', () => occurrencesQuery.isLoading);
  const focusTarget = createCalendarFocusTarget(
    targetRequest,
    occurrencesQuery
  );
  // The locator supplies a date before it supplies an occurrence. Page there
  // now; only chip selection needs the resolved event identity and data.
  const navigationTarget = createMemo<CalendarDateTarget | undefined>(() => {
    const request = targetRequest();
    if (!request) return undefined;
    return {
      date: new Date(request.range.start),
      requestId: request.requestId,
      requestedAt: request.requestedAt,
    };
  });

  const markEventRead = (eventId: string) => {
    fireAndForget(
      markNotificationsForEntityAsRead(notificationSource, {
        type: 'calendar_event',
        id: eventId,
      }),
      'calendar-notification-read'
    );
  };

  const setFocusedEventId = (
    eventId: string | undefined,
    landedOccurrenceKey?: string
  ) => {
    const next = eventId ?? '';
    if (aimingEventId !== undefined) {
      if (!next) return;
      const landed = next === aimingEventId;
      aimingEventId = undefined;
      if (landed) {
        // List activation already marks its row; landing must not send a second
        // overlapping read write that could interfere with optimistic rollback.
        // A link has no row behind it, so its landing marks the event instead.
        const openedByLink =
          !panel.isInlinePreview &&
          contentTarget().focusRequestId === undefined;
        if (openedByLink) markEventRead(next);
        return;
      }
    }
    // Details that follow a move, which can come from another device while
    // nobody looks, name the event they marked read when they opened.
    const followedMove =
      landedOccurrenceKey !== undefined && search.eventId === next;
    if (eventId && !followedMove) markEventRead(eventId);
    // Inline, a dismissed popover is not a destination change: the host's
    // selection still names this event, and clearing it would make the next
    // request for the same event a navigation.
    if (!next && panel.isInlinePreview) return;
    // A moved event's details land on its new occurrence; a locator for the
    // old one, its key or only its dates (a Home row's), may no longer find it.
    const staleLocator =
      landedOccurrenceKey !== undefined &&
      search.occurrenceKey !== landedOccurrenceKey &&
      (search.occurrenceKey !== '' || search.startDate !== '');
    if (search.eventId === next && !staleLocator) return;
    locallyWrittenEventId = next;
    // A locally focused event is already on screen; drop the locator with it.
    setSearch({ eventId: next }, { mode: 'replace', history: 'replace' });
  };
  const setPeriodView = (period: CalendarPeriodView) => {
    if (routeParams.period === period) return;
    fireAndForget(
      navigate({ route: props.route, params: { period } }),
      'calendar-view'
    );
  };

  onMount(() => {
    analytics.pageView('calendar');
    analytics.track('open_view', { viewId: 'calendar' });
  });

  return (
    <CalendarFocusContextProvider
      target={focusTarget}
      navigationTarget={navigationTarget}
    >
      <CalendarViewContextProvider
        periodView={routeParams.period}
        focusedEventId={routeTarget().eventId}
        onPeriodViewChange={setPeriodView}
        onFocusedEventIdChange={setFocusedEventId}
      >
        <Workspace headerLeading={props.headerLeading} />
      </CalendarViewContextProvider>
    </CalendarFocusContextProvider>
  );
}

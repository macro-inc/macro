import { SearchBar } from '@app/components/view-shell';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import { useCalendarOccurrenceData } from '@app/features/calendar/hooks/use-calendar-occurrence-data';
import { useCalendarSearchUiFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { defaultComposerValues } from '@app/features/calendar/primitives/default-composer-values';
import { DEFAULT_CALENDAR_SOURCE } from '@app/features/calendar/types';
import { isCalendarRangeSupported } from '@app/features/calendar/utils/calendar-supported-range';
import {
  conferenceJoinUrl,
  safeConferenceUrl,
} from '@app/features/calendar/utils/conference-link';
import {
  calendarMacroCallUrl,
  macroCallUrl,
} from '@app/features/calendar/utils/macro-call-link';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { IS_MAC } from '@core/constant/isMac';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  HighlightRender,
  parseSearchHighlightSegments,
} from '@core/util/searchHighlight';
import { openExternalUrl } from '@core/util/url';
import EmptyStateCalendarSearchGraphic from '@design/empty-state-calendar-search.svg';
import type { EntityData, WithSearch } from '@entity';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import QuotesIcon from '@icon/system/regular/quotes.svg';
import VideoCameraIcon from '@icon/system/regular/video-camera.svg';
import { Popover } from '@kobalte/core/popover';
import { useCalendarSearchPreviewsQuery } from '@queries/calendar/mention-preview';
import { createCalendarOccurrenceQueryRange } from '@queries/calendar/occurrences';
import {
  useSearchSoupQuery,
  validateSearchServiceText,
} from '@queries/soup/search';
import { Button, cn, EmptyStatePanel, MenuLayer, Tooltip } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { CALENDAR_ONLY_SEARCH_FILTERS } from '../calendar-only-search-filters';
import { createCalendarRange } from '../calendar-range';
import {
  eventTimeFromOccurrenceKey,
  openCalendarEventSplit,
} from '../open-calendar-event';
import {
  CalendarSearchFilters,
  DEFAULT_CALENDAR_SEARCH_FILTERS,
} from './CalendarSearchFilters';
import {
  CalendarEventPreviewContent,
  CalendarSearchLoadingRows,
  formatEventWhen,
} from './calendar-search-preview';
import { useOpenEventComposer } from './use-open-event-composer';

type CalendarSearchResult = WithSearch<
  Extract<EntityData, { type: 'calendar_event' }>
>;

const searchEventKey = (eventId: string, occurrenceKey?: string) =>
  JSON.stringify([eventId, occurrenceKey ?? null]);

type CalendarMeetingLink = {
  url: string;
  kind: 'macro' | 'google' | 'other';
  /** Another product's name; a Macro call and another conference link have none. */
  label?: string;
};

const joinLabel = (link: CalendarMeetingLink) => {
  if (link.kind === 'macro') return t('calendar.joinMacroCall');
  return link.label
    ? t('calendar.searchJoin', { name: link.label })
    : t('calendar.searchJoinMeeting');
};

type CalendarSearchEventDetails = {
  conferenceUrl?: string;
  accountEmail?: string;
  description?: string;
  location?: string;
};

function googleMeetUrlInText(value?: string): string | undefined {
  for (const candidate of value?.match(/https?:\/\/[^\s<>"']+/gi) ?? []) {
    const url = safeConferenceUrl(candidate.replace(/&amp;/g, '&'));
    if (url && new URL(url).hostname === 'meet.google.com') return url;
  }
  return undefined;
}

function meetingLinkForEvent(
  event: CalendarSearchResult,
  details?: CalendarSearchEventDetails
): CalendarMeetingLink | undefined {
  // Search metadata describes the series, not a selected recurring instance.
  if (event.isRecurring && (!event.occurrenceKey || !details)) return undefined;

  const description =
    details?.description ?? (event.isRecurring ? undefined : event.description);
  const macro = calendarMacroCallUrl({
    description,
    location: details?.location,
  });
  if (macro) return { url: macro, kind: 'macro' };

  const googleContent =
    googleMeetUrlInText(details?.location) ?? googleMeetUrlInText(description);
  if (googleContent) {
    return { url: googleContent, kind: 'google', label: 'Google Meet' };
  }

  const conference = safeConferenceUrl(
    details?.conferenceUrl ?? event.conferenceUrl
  );
  if (!conference) return undefined;
  const macroConference = calendarMacroCallUrl({ conferenceUrl: conference });
  if (macroConference) {
    return { url: macroConference, kind: 'macro' };
  }
  const google = new URL(conference).hostname === 'meet.google.com';
  return {
    url: conference,
    kind: google ? 'google' : 'other',
    label: google ? 'Google Meet' : undefined,
  };
}

/**
 * Keyword search over the caller's calendar events, opened from the calendar
 * header. Selecting a result re-aims the singleton Calendar view at that
 * occurrence, the same navigation an event mention or soup row performs.
 */
export function CalendarSearch(
  props: {
    page?: boolean;
    compact?: boolean;
    expanded?: boolean;
    popupReady?: boolean;
    onExpand?: () => void;
    onDismiss?: () => void;
    onOpenChange?: (open: boolean) => void;
  } = {}
) {
  const searchEnabled = useCalendarSearchUiFlag();
  return (
    <Show when={searchEnabled()}>
      <CalendarSearchControl
        page={props.page}
        compact={props.compact}
        expanded={props.expanded}
        popupReady={props.popupReady}
        onExpand={props.onExpand}
        onDismiss={props.onDismiss}
        onOpenChange={props.onOpenChange}
      />
    </Show>
  );
}

function CalendarSearchControl(props: {
  page?: boolean;
  compact?: boolean;
  expanded?: boolean;
  popupReady?: boolean;
  onExpand?: () => void;
  onDismiss?: () => void;
  onOpenChange?: (open: boolean) => void;
}) {
  const calendarView = useCalendarView();
  // The standalone page has no visible grid; preview requests supply metadata.
  const navigation = props.page ? undefined : useCalendarNavigation();
  const panel = useSplitPanelOrThrow();
  const openEventComposer = useOpenEventComposer();
  const [open, setOpenInternal] = createSignal(!!props.page);
  const setOpen = (next: boolean) => {
    setOpenInternal(next);
    props.onOpenChange?.(next);
    if (!next) {
      setActiveRow(0);
      setPreviewTarget(null);
      props.onDismiss?.();
    }
  };
  const [rawQuery, setRawQuery] = createSignal('');
  const [filters, setFilters] = createSignal(DEFAULT_CALENDAR_SEARCH_FILTERS);
  let inputRef: HTMLInputElement | undefined;
  let searchButton: HTMLButtonElement | undefined;
  let popupRef: HTMLDivElement | undefined;
  let refocusingField = false;
  const dismissSearch = () => {
    // Closing the results unmounts whatever inside them held focus, which
    // would drop it to the page body and send the next Tab to the top of the
    // page: give it back to the field the results opened from.
    const focusInPopup = !!popupRef?.contains(document.activeElement);
    inputRef?.blur();
    setOpen(false);
    if (props.onDismiss) queueMicrotask(() => searchButton?.focus());
    else if (focusInPopup) {
      refocusingField = true;
      inputRef?.focus({ preventScroll: true });
      refocusingField = false;
    }
  };
  let listRef: HTMLDivElement | undefined;
  const [activeRow, setActiveRow] = createSignal(0);
  // Set to the chosen result when it falls outside the navigable range: the
  // popover then floats a read-only preview of it in place of the search body.
  const [previewTarget, setPreviewTarget] =
    createSignal<CalendarSearchResult | null>(null);

  const query = createMemo(() => rawQuery().trim());
  const searchable = () => validateSearchServiceText(query());
  onMount(() => {
    if (props.page) inputRef?.focus();
  });
  const popupVisible = () => props.popupReady !== false && query().length > 0;
  const debouncedQuery = debouncedDependent(query, 250);

  const searchQuery = useSearchSoupQuery(
    () => {
      const selected = filters();
      return {
        params: { page_size: 25 },
        body: {
          search_on: selected.searchOn,
          match_type: selected.matchType,
          query: debouncedQuery(),
          filters: {
            ...CALENDAR_ONLY_SEARCH_FILTERS,
            calendar_event_filters:
              selected.statuses.length ||
              selected.organizers.length ||
              selected.attendees.length
                ? {
                    statuses: selected.statuses.length
                      ? selected.statuses
                      : undefined,
                    organizers: selected.organizers.length
                      ? selected.organizers
                      : undefined,
                    attendees: selected.attendees.length
                      ? selected.attendees
                      : undefined,
                  }
                : undefined,
          },
        },
      };
    },
    () => ({ enabled: open() && searchable() })
  );

  // Trust the results only once the debounce has caught up to what the user
  // typed AND the fetch for it has settled. Otherwise, for up to the debounce
  // interval after a keystroke, `searchQuery.data` still holds the previous
  // query's rows — which would show stale hits and let Enter open the old
  // first event. Mirrors the soup search's `isSearchServiceDebounceSettled`.
  const isCurrent = () =>
    searchable() &&
    query() === debouncedQuery() &&
    !searchQuery.isPending &&
    !(searchQuery.isFetching && !searchQuery.isFetchingNextPage);

  const results = createMemo<CalendarSearchResult[]>(() => {
    if (!isCurrent()) return [];
    return (searchQuery.data ?? []).filter(
      (entity): entity is CalendarSearchResult =>
        entity.type === 'calendar_event'
    );
  });

  const isLoading = () => searchable() && !isCurrent();
  usePending(
    'calendar.search.results',
    () => open() && isLoading() && !searchQuery.isError
  );

  const searchPreviews = useCalendarSearchPreviewsQuery(() =>
    open()
      ? results().map((event) => ({
          eventId: event.id,
          occurrenceKey: event.occurrenceKey,
        }))
      : []
  );
  const previewEventDetails = createMemo(() => {
    const details = new Map<string, CalendarSearchEventDetails>();
    if (!searchPreviews.isSuccess) return details;
    const previews = searchPreviews.data;
    if (!previews) return details;
    const matches = results();
    previews.forEach((item, index) => {
      const match = matches[index];
      const preview = item.event;
      if (item.type !== 'access' || !match || !preview) return;
      if (item.eventId !== match.id) return;
      // The preview can fall back to a different occurrence outside the
      // materialized range. Never attribute its links to the selected instance.
      if (match.occurrenceKey && preview.occurrenceKey !== match.occurrenceKey)
        return;
      details.set(searchEventKey(match.id, match.occurrenceKey), {
        description: preview.description ?? undefined,
        location: preview.location ?? undefined,
      });
    });
    return details;
  });

  const visibleOccurrences = useCalendarOccurrenceData({
    range: () => {
      const range = navigation?.visibleRange();
      return range
        ? createCalendarOccurrenceQueryRange(range.start, range.end)
        : undefined;
    },
    sourceById: calendarView.sourceById,
    sourcesReady: calendarView.sourcesReady,
    isSourceVisible: calendarView.isSourceVisible,
    queryOptions: () => ({ enabled: open(), pollWhileSyncing: false }),
  });

  // Search results have no calendar IDs. Match loaded occurrences for colors
  // and full instance content while the batched preview request resolves.
  const activeEventDetails = createMemo(() => {
    const byId = new Map<string, { color: string; location?: string }>();
    const byOccurrence = new Map<string, CalendarSearchEventDetails>();
    if (!open() || !visibleOccurrences.occurrencesQuery.isSuccess) {
      return { byId, byOccurrence };
    }
    for (const event of visibleOccurrences.events()) {
      byId.set(event.eventId, {
        color: event.calendar.color,
        location: event.location,
      });
      byOccurrence.set(searchEventKey(event.eventId, event.occurrenceKey), {
        conferenceUrl: event.conferenceUrl,
        accountEmail: event.calendar.emailAddress,
        description: event.description,
        location: event.location,
      });
    }
    return { byId, byOccurrence };
  });
  const colorForEvent = (eventId: string) =>
    activeEventDetails().byId.get(eventId)?.color ??
    DEFAULT_CALENDAR_SOURCE.color;
  const detailsForEvent = (event: CalendarSearchResult) => {
    const key = searchEventKey(event.id, event.occurrenceKey);
    return (
      activeEventDetails().byOccurrence.get(key) ??
      previewEventDetails().get(key)
    );
  };
  const locationForEvent = (event: CalendarSearchResult) => {
    const location =
      detailsForEvent(event)?.location ??
      (!event.isRecurring
        ? activeEventDetails().byId.get(event.id)?.location
        : undefined);
    return location && !macroCallUrl(location.trim()) ? location : undefined;
  };
  const subtitleForEvent = (event: CalendarSearchResult) =>
    [
      formatEventWhen(event.time, calendarView.displaySettings.timeFormat),
      locationForEvent(event)?.trim(),
    ]
      .filter(Boolean)
      .join(' · ');
  // The guests or organizer a typed word found the event by, marked where it
  // matched; a title match carries none.
  const matchedPeopleForEvent = (event: CalendarSearchResult) =>
    (event.search.contentHitData ?? []).map((hit) => hit.content).join(', ');
  const unmarked = (text: string) =>
    parseSearchHighlightSegments(text)
      .map((segment) => segment.text)
      .join('');

  // Keyboard-highlighted result, clamped so it stays valid as results change.
  const activeIndex = () => {
    const len = results().length;
    return len === 0 ? -1 : Math.min(Math.max(activeRow(), 0), len - 1);
  };
  const moveActive = (delta: number) => {
    const len = results().length;
    if (len === 0) return;
    const next = Math.min(Math.max(activeIndex() + delta, 0), len - 1);
    setActiveRow(next);
    listRef
      ?.querySelector(`[data-result-index="${next}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  };

  const openResult = (event: CalendarSearchResult) => {
    // Resolve the same locator range a go-to would build: the occurrence key
    // anchors it on its own; without one the master's own time stands in.
    const time = event.occurrenceKey
      ? eventTimeFromOccurrenceKey(event.occurrenceKey)
      : event.time;
    const range = time ? createCalendarRange(time) : undefined;

    if (range && isCalendarRangeSupported(range)) {
      setOpen(false);
      fireAndForget(
        openCalendarEventSplit({
          eventId: event.id,
          occurrenceKey: event.occurrenceKey,
          time: event.occurrenceKey ? undefined : event.time,
        }),
        'calendar-view'
      );
      return;
    }

    // Older than the backend's rolling window: the calendar can't navigate to
    // this occurrence, so float a read-only preview instead of a dead click.
    setPreviewTarget(event);
  };

  const closePreview = () => {
    // The <Show> swaps the input back in synchronously, so the ref is live by
    // the next line — no rAF needed to refocus.
    setPreviewTarget(null);
    focusInput();
  };

  const focusInput = () => {
    inputRef?.focus();
    inputRef?.select();
  };
  createEffect(
    on(
      () => props.expanded,
      (expanded, previous) => {
        if (expanded === undefined) return;
        if (!expanded) {
          setOpen(false);
          return;
        }
        // The header's collapse measure passes undefined for a moment while
        // Search is open; selecting the text again then would let the next
        // keystroke replace what was typed.
        if (previous !== false) return;
        focusInput();
        setOpen(true);
      }
    )
  );
  const changeQuery = (value: string) => {
    setRawQuery(value);
    setActiveRow(0);
    if (!props.page) setOpen(true);
  };
  const filterActions = () => (
    <Show when={props.page || !props.compact || open()}>
      <div class="flex shrink-0 items-center gap-1">
        <Show when={rawQuery().trim()}>
          <Button
            aria-label={t('calendar.searchExact')}
            tooltip={t('calendar.searchExact')}
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-pressed={filters().matchType === 'exact'}
            class={filters().matchType === 'exact' ? 'bg-active text-ink' : ''}
            onPointerDown={(event) => event.preventDefault()}
            onClick={() =>
              setFilters((current) => ({
                ...current,
                matchType: current.matchType === 'exact' ? 'partial' : 'exact',
              }))
            }
          >
            <QuotesIcon class="size-4" />
          </Button>
        </Show>
        <CalendarSearchFilters value={filters()} onChange={setFilters} />
      </div>
    </Show>
  );

  const handleSearchKeyDown = (event: KeyboardEvent) => {
    // Escape from inside the results leaves the field focused with them
    // closed: keys must not act on results no one can see, and an arrow opens
    // them again.
    if (!props.page && !open()) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        setOpen(true);
      }
      return;
    }
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      moveActive(1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      moveActive(-1);
    } else if (event.key === 'Enter') {
      const active = results()[activeIndex()];
      if (active) {
        event.preventDefault();
        openResult(active);
      }
    }
  };

  // Cmd+F focuses the inline search or opens the compact search popover.
  // The compact popover's portal holds focus outside the split scope; while open,
  // handleContentKeyDown re-selects the query there.
  const searchHotkey = registerHotkey({
    hotkey: 'cmd+f',
    scopeId: panel.splitHotkeyScope,
    hotkeyToken: TOKENS.calendar.search,
    description: () => t('calendar.searchEvents'),
    runWithInputFocused: true,
    keyDownHandler: () => {
      if (props.expanded === false) props.onExpand?.();
      else {
        focusInput();
        setOpen(true);
      }
      return true;
    },
  });
  onCleanup(searchHotkey.dispose);

  // The portal content lives outside the split hotkey scope, so a second Cmd+F
  // never reaches the split-scoped opener above — handle it here so it
  // re-selects the query instead of falling through to the browser find dialog.
  // Match the app's `cmd+f` semantics: the platform modifier (Cmd on Mac, not
  // Ctrl) and a case-insensitive key so Caps Lock still hits.
  const handleContentKeyDown = (event: KeyboardEvent) => {
    const cmdPressed = IS_MAC ? event.metaKey : event.ctrlKey;
    if (cmdPressed && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      // The input is unmounted while the preview shows, so go back to it first.
      if (previewTarget()) closePreview();
      else focusInput();
    }
  };

  const emptyStateActions = () => {
    if (!props.page) return {};
    return {
      primaryAction: {
        label: t('calendar.searchCreateEvent'),
        onClick: () =>
          fireAndForget(
            openEventComposer({
              initialValues: {
                ...defaultComposerValues(new Date(), true),
                title: query(),
              },
            }),
            'calendar-search'
          ),
      },
      secondaryAction: {
        label: t('calendar.searchClear'),
        onClick: () => {
          changeQuery('');
          focusInput();
        },
      },
    };
  };
  const resultsBody = () => (
    <>
      <Show
        when={previewTarget()}
        fallback={
          <>
            <Show when={!searchable()}>
              <EmptyStatePanel
                centered
                graphic={EmptyStateCalendarSearchGraphic}
                graphicClass="size-28"
                title={t('calendar.searchFind')}
                titleClass="text-sm"
                description={t('calendar.searchHint')}
                descriptionClass="text-xs leading-5"
                {...emptyStateActions()}
                topSpacerClass={props.page ? 'grow basis-0' : 'basis-0'}
                class={
                  props.page
                    ? 'min-h-0 flex-1 px-4 pb-0 touch:pt-0 @4xl:px-4'
                    : 'h-auto min-h-44 px-4 pb-4 pt-3 touch:pt-3 @4xl:px-4'
                }
              />
            </Show>
            <Show when={searchable()}>
              <div
                ref={listRef}
                class={cn(
                  props.page
                    ? 'flex min-h-0 flex-1 flex-col overflow-y-auto py-2'
                    : 'max-h-80 overflow-y-auto p-1'
                )}
              >
                <Show
                  when={!searchQuery.isError}
                  fallback={
                    <p role="alert" class="p-4">
                      {t('calendar.searchFailed')}{' '}
                      <Button
                        variant="ghost"
                        onClick={() =>
                          fireAndForget(
                            searchQuery.refetch(),
                            'calendar-search'
                          )
                        }
                      >
                        {t('calendar.retry')}
                      </Button>
                    </p>
                  }
                >
                  <Show
                    when={!isLoading()}
                    fallback={<CalendarSearchLoadingRows />}
                  >
                    <Show
                      when={results().length > 0}
                      fallback={
                        <EmptyStatePanel
                          centered
                          graphic={EmptyStateCalendarSearchGraphic}
                          graphicClass="size-28"
                          title={t('calendar.searchEmpty')}
                          titleClass="text-sm"
                          description={t('calendar.searchNoResults', {
                            query: query(),
                          })}
                          descriptionClass="text-xs leading-5"
                          topSpacerClass={
                            props.page ? 'grow basis-0' : 'basis-0'
                          }
                          {...emptyStateActions()}
                          class={
                            props.page
                              ? 'min-h-0 flex-1 px-4 pb-0 touch:pt-0 @4xl:px-4'
                              : 'h-auto min-h-44 px-4 pb-4 pt-3 touch:pt-3 @4xl:px-4'
                          }
                        />
                      }
                    >
                      <For each={results()}>
                        {(event, index) => {
                          let peopleElement: HTMLSpanElement | undefined;
                          return (
                            <div
                              data-result-index={index()}
                              class={cn(
                                'flex w-full items-center gap-1.5 rounded-lg',
                                props.page
                                  ? 'min-h-16 border-b border-edge-muted py-2'
                                  : 'p-1.5 px-2',
                                !props.page &&
                                  index() === activeIndex() &&
                                  'bg-active'
                              )}
                              onMouseMove={() => setActiveRow(index())}
                            >
                              <Tooltip.Root measureTarget={() => peopleElement}>
                                <Tooltip.Trigger
                                  as="button"
                                  type="button"
                                  class="min-w-0 flex-1 rounded-md text-left outline-none focus-visible:ring-2 focus-visible:ring-edge-focus"
                                  classList={{ 'min-h-11': props.page }}
                                  onClick={() => openResult(event)}
                                >
                                  <span class="flex min-w-0 items-center gap-1.5">
                                    <span
                                      aria-hidden="true"
                                      class="size-2.5 shrink-0 rounded-sm"
                                      style={{
                                        'background-color': colorForEvent(
                                          event.id
                                        ),
                                      }}
                                    />
                                    <span class="min-w-0 truncate text-sm text-ink">
                                      {event.name ||
                                        t('calendar.searchUntitled')}
                                    </span>
                                  </span>
                                  <Show when={subtitleForEvent(event)}>
                                    {(label) => (
                                      <span class="block truncate pl-4 text-xs text-ink-muted">
                                        {label()}
                                      </span>
                                    )}
                                  </Show>
                                  <Show when={matchedPeopleForEvent(event)}>
                                    {(people) => (
                                      <span
                                        ref={peopleElement}
                                        data-calendar-search-people=""
                                        class="block truncate pl-4 text-xs text-ink-muted"
                                      >
                                        <HighlightRender text={people()} />
                                      </span>
                                    )}
                                  </Show>
                                </Tooltip.Trigger>
                                <Show when={matchedPeopleForEvent(event)}>
                                  {(people) => (
                                    <Tooltip.Portal>
                                      <Tooltip.Content>
                                        {unmarked(people())}
                                      </Tooltip.Content>
                                    </Tooltip.Portal>
                                  )}
                                </Show>
                              </Tooltip.Root>
                              <Show
                                when={meetingLinkForEvent(
                                  event,
                                  detailsForEvent(event)
                                )}
                              >
                                {(link) => (
                                  <Button
                                    aria-label={joinLabel(link())}
                                    tooltip={joinLabel(link())}
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    class={cn(
                                      'px-2',
                                      link().kind === 'google'
                                        ? 'bg-blue text-button-primary-ink light-mode:not-touch:not-disabled:hover:text-button-primary-ink dark-mode:bg-blue-bg dark-mode:text-blue-ink dark-mode:not-touch:not-disabled:hover:bg-blue-hover dark-mode:not-touch:not-disabled:hover:text-blue-ink'
                                        : 'bg-hover text-ink not-touch:not-disabled:hover:bg-active not-touch:not-disabled:hover:text-ink'
                                    )}
                                    onClick={() =>
                                      openExternalUrl(
                                        conferenceJoinUrl(
                                          link().url,
                                          detailsForEvent(event)?.accountEmail
                                        )
                                      )
                                    }
                                  >
                                    <VideoCameraIcon class="size-3.5" />
                                    {link().kind === 'macro'
                                      ? 'Macro'
                                      : link().kind === 'google'
                                        ? 'Meet'
                                        : t('calendar.searchJoinAction')}
                                  </Button>
                                )}
                              </Show>
                            </div>
                          );
                        }}
                      </For>
                    </Show>
                  </Show>
                </Show>
              </div>
            </Show>
          </>
        }
      >
        {(event) => (
          <CalendarEventPreviewContent
            event={event()}
            color={colorForEvent(event().id)}
            location={locationForEvent(event())}
            timeFormat={calendarView.displaySettings.timeFormat}
            onBack={closePreview}
          />
        )}
      </Show>
    </>
  );

  const pageField = () => (
    <Show when={!previewTarget()}>
      <SearchBar
        ref={(element) => (inputRef = element)}
        class="w-full shrink-0"
        label={t('calendar.searchEvents')}
        value={rawQuery()}
        onValueChange={changeQuery}
        onKeyDown={handleSearchKeyDown}
        placeholder={t('calendar.searchEvents')}
        actions={filterActions()}
      />
    </Show>
  );
  if (props.page)
    return (
      <div class="flex min-h-0 flex-1 flex-col gap-3 bg-page px-4">
        {pageField()}
        {resultsBody()}
      </div>
    );

  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement="bottom-start"
      gutter={6}
      flip
    >
      <div class="relative h-[var(--view-search-height,2.5rem)] min-w-0 w-full flex-1">
        <Popover.Anchor
          as="div"
          class="h-[var(--view-search-height,2.5rem)] w-full"
        >
          {/* Hidden, not unmounted, while the field shows: the header's collapse
              measure shows the field for a moment, and a remounted icon would
              lose the keyboard focus that dismissing gave it. */}
          <Button
            aria-label={t('calendar.searchEvents')}
            tooltip={{
              content: t('calendar.searchEvents'),
              hotkey: TOKENS.calendar.search,
            }}
            ref={searchButton}
            type="button"
            variant="secondary"
            size="icon-md"
            class={props.expanded === false ? undefined : 'hidden'}
            aria-expanded="false"
            aria-haspopup="dialog"
            onClick={props.onExpand}
          >
            <SearchIcon class="size-4" />
          </Button>
          {/* Keep the input mounted while its width animates; inert removes collapsed controls from keyboard navigation. */}
          <div
            aria-hidden={props.expanded === false}
            inert={props.expanded === false}
            class="absolute inset-x-0 top-0 overflow-hidden rounded-full transition-opacity duration-150 motion-reduce:transition-none"
            classList={{
              'pointer-events-none opacity-0': props.expanded === false,
            }}
          >
            <SearchBar
              ref={(element) => (inputRef = element)}
              label={t('calendar.searchEvents')}
              class="has-[input:focus-visible]:ring-inset"
              onClose={props.onDismiss ? dismissSearch : undefined}
              value={rawQuery()}
              onValueChange={changeQuery}
              actions={filterActions()}
              onClick={() => setOpen(true)}
              onFocus={() => {
                if (!refocusingField) setOpen(true);
              }}
              onKeyDown={handleSearchKeyDown}
              onEscape={dismissSearch}
              hotkey="cmd+f"
              placeholder={t('common.search')}
            />
          </div>
        </Popover.Anchor>
      </div>
      <Popover.Portal>
        <MenuLayer>
          {/* While the popup is hidden, clicks must reach the header under it:
              Kobalte sets `pointer-events: auto` inline on the content (only
              `!` beats it) and wraps it in a positioner of the same size. */}
          <div
            class="contents"
            classList={{
              '[&>[data-popper-positioner]]:pointer-events-none':
                !popupVisible(),
            }}
          >
            <Popover.Content
              ref={popupRef}
              class="portal-scope z-modal outline-none transition-opacity duration-200 ease-out motion-reduce:transition-none"
              classList={{
                'pointer-events-none! opacity-0': !popupVisible(),
              }}
              aria-hidden={!popupVisible() ? true : undefined}
              inert={!popupVisible()}
              onOpenAutoFocus={(event) => {
                event.preventDefault();
              }}
              onCloseAutoFocus={(event) => {
                event.preventDefault();
              }}
              onEscapeKeyDown={(event) => {
                event.preventDefault();
                dismissSearch();
              }}
              onKeyDown={handleContentKeyDown}
              onPointerDownOutside={(event) => {
                // Hidden results stay open while the field has focus; a
                // press then is meant for the grid.
                if (popupVisible()) closeMenuWithoutCreatingEvent(event);
              }}
              onInteractOutside={(event) => {
                const target = event.detail.originalEvent.target;
                if (
                  target instanceof Element &&
                  target.closest('[data-calendar-search-filters]')
                ) {
                  event.preventDefault();
                }
                // The header dismisses after a period control's click. Collapsing
                // on pointerdown can move that control before mouseup and lose the click.
                if (
                  target instanceof Element &&
                  target.closest('[data-calendar-period-controls]') &&
                  inputRef
                    ?.closest('[data-view-shell-top-bar]')
                    ?.contains(target)
                ) {
                  event.preventDefault();
                }
                if (
                  target instanceof Node &&
                  inputRef?.closest('[data-search-bar]')?.contains(target)
                ) {
                  event.preventDefault();
                }
              }}
            >
              <div
                class={cn(
                  'menu-surface max-w-[calc(100vw-2rem)] overflow-hidden transition-[translate] duration-200 ease-out motion-reduce:transition-none',
                  'w-[var(--kb-popper-anchor-width)]'
                )}
                classList={{
                  '-translate-y-1': !popupVisible(),
                }}
              >
                {resultsBody()}
              </div>
            </Popover.Content>
          </div>
        </MenuLayer>
      </Popover.Portal>
    </Popover>
  );
}

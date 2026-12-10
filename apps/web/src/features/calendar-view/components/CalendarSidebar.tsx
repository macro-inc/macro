import {
  CollapsibleSection,
  createCollapsedSidebarSectionsStorage,
  setSidebarSectionCollapsed,
  useViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { CopyAvailabilityButton } from '@app/features/calendar/availability/CopyAvailabilityButton';
import { CalendarSettingsDropdown } from '@app/features/calendar/components/CalendarSettingsDropdown';
import { CalendarSwatch } from '@app/features/calendar/components/CalendarSwatch';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { MonthYearPickerPopover } from '@app/features/calendar/components/month-picker/MonthPickerPopover';
import { SourceControls } from '@app/features/calendar/components/SourceControls';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import {
  type TeamOooRow,
  teamOooRows,
} from '@app/features/calendar/core/team-ooo-rows';
import { useSetCalendarColor } from '@app/features/calendar/hooks/use-calendar-color';
import { useCalendarTeamOooFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import {
  type TeamOooWindow,
  teamOooSourceId,
  useUpcomingTeamOoo,
} from '@app/features/calendar/hooks/use-team-ooo';
import {
  DEFAULT_CALENDAR_SOURCE,
  isCalendarEventVisible,
  TEAM_OOO_SOURCE_ID,
} from '@app/features/calendar/types';
import { calendarMonthLabel } from '@app/features/calendar/utils/calendar-label';
import { isKeyboardActivation } from '@app/features/calendar/utils/composer-focus';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { eventRecurrenceDescription } from '@app/features/calendar/utils/recurrence';
import { SidebarRoutineSuggestions } from '@app/features/routine-suggestions/routine-suggestions';
import {
  type TutorialEntryWording,
  TutorialSidebarItem,
} from '@app/features/video-tutorials';
import { formatLocale, t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import { beginInteraction } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, tryMacroId } from '@core/user';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import GearIcon from '@icon/system/regular/gear.svg';
import { Popover } from '@kobalte/core/popover';
import type { TeamWithMembers } from '@service-auth/generated/schemas/teamWithMembers';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  type CalendarMonthSelectorProps,
  Checkbox,
  cn,
  Calendar as MiniCalendar,
  Skeleton,
} from '@ui';
import { tourTarget } from '@ui/components/Tour';
import { getDaysInMonth } from 'date-fns';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { CalendarCallSidebar } from '../calendar-call-sidebar';
import { useCalendarFocus } from '../calendar-focus-target';
import { createSidebarSectionOpen } from '../primitives/create-sidebar-section-open';
import { CALENDAR_TOUR } from '../tour';
import { CalendarBookingLinksSection } from '../views/booking-links-section';
import { MobileCalendarSidebar } from '../views/mobile/calendar-sidebar';
import { CalendarTasksSection } from '../views/tasks-section';
import {
  CalendarCreateBookingLinkItem,
  CalendarCreateCallItem,
  CalendarCreateEventItem,
} from './CalendarCreateItems';
import { CalendarCreateMenu } from './CalendarCreateMenu';
import { ConnectCalendarsPromotion } from './ConnectCalendarsPromotion';
import {
  TeamOooMemberPopoverContent,
  useTeamOooMemberChoice,
} from './TeamOooMemberPicker';

function MiniMonthControl(props: CalendarMonthSelectorProps) {
  const [open, setOpen] = createSignal(false);
  return (
    <MonthYearPickerPopover
      value={props.month}
      open={open()}
      onOpenChange={setOpen}
      triggerSize="sm"
      onChange={props.onChange}
      onGoToDate={(date) =>
        props.onChange(new Date(date.getFullYear(), date.getMonth(), 1))
      }
    >
      <span class="min-w-0 truncate">{calendarMonthLabel(props.month)}</span>
      <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
    </MonthYearPickerPopover>
  );
}
export function CalendarMiniCalendar() {
  const calendarView = useCalendarView();
  const navigation = useCalendarNavigation();
  const initialDate = new Date();

  const currentDate = createMemo(() => navigation.activeDate() ?? initialDate);
  const [focusedDay, setFocusedDay] = createSignal(currentDate());
  const [month, setMonth] = createSignal(currentDate());
  const highlightedRange = createMemo(navigation.weekRange);

  // Keep focus local and clamp month-end dates so shorter months stay tabbable.
  return (
    <MiniCalendar
      monthControl={MiniMonthControl}
      required
      fixedWeeks
      startOfWeek={calendarView.displaySettings.weekStartsOn}
      value={currentDate()}
      focusedDay={focusedDay()}
      highlightedRange={highlightedRange()}
      month={month()}
      onMonthChange={(nextMonth) => {
        setMonth(nextMonth);
        setFocusedDay(
          new Date(
            nextMonth.getFullYear(),
            nextMonth.getMonth(),
            Math.min(focusedDay().getDate(), getDaysInMonth(nextMonth))
          )
        );
      }}
      onFocusedDayChange={setFocusedDay}
      onValueChange={(date) => {
        if (!date) return;
        setMonth(date);
        navigation.gotoDate(date);
      }}
    />
  );
}

const CALENDAR_TUTORIAL_WORDING: TutorialEntryWording = {
  label: () => t('calendar.watchTutorial'),
  description: (length) => t('calendar.watchTutorialDescription', { length }),
  dismiss: () => t('calendar.dismissTutorial'),
};

function UpcomingEventsSection() {
  const section = createSidebarSectionOpen({
    key: 'calendar-upcoming-sidebar',
    sectionId: 'upcoming',
  });

  return (
    <CollapsibleSection.Root
      sectionId="upcoming"
      sectionLabel={t('calendar.upcomingEvents')}
      open={section.open()}
      onOpenChange={section.setOpen}
    >
      <CollapsibleSection.Header ref={tourTarget(CALENDAR_TOUR.upcoming)}>
        <CollapsibleSection.Trigger class="min-w-0 flex-1">
          <span class="min-w-0 truncate">{t('calendar.upcomingEvents')}</span>
          <CollapsibleSection.Indicator />
        </CollapsibleSection.Trigger>
        <CopyAvailabilityButton class="size-(--sidebar-control-size) rounded-lg" />
      </CollapsibleSection.Header>
      <CollapsibleSection.Content>
        <CalendarCallSidebar />
      </CollapsibleSection.Content>
    </CollapsibleSection.Root>
  );
}

export function CalendarSourcesSection() {
  const calendarView = useCalendarView();
  const setCalendarColor = useSetCalendarColor();
  const userId = useUserId();
  const teamOooEnabled = useCalendarTeamOooFlag();
  const members = calendarView.teamOooMembers;
  const showTeam = () => teamOooEnabled() && members().length > 0;
  const ownSources = createMemo(() =>
    calendarView
      .sources()
      .filter((source) => source.id !== DEFAULT_CALENDAR_SOURCE.id)
  );
  const [groups, setGroups] = makePersistedState(
    createStore({ collapsedSidebarSectionIds: [TEAM_OOO_SOURCE_ID] }),
    {
      storages: createCollapsedSidebarSectionsStorage({
        key: 'calendar-sidebar-groups',
        userId,
        restore: true,
      }),
    }
  );
  const isGroupOpen = (id: string) =>
    !groups.collapsedSidebarSectionIds.includes(id);
  const setGroupOpen = (id: string, open: boolean) =>
    setGroups(
      'collapsedSidebarSectionIds',
      setSidebarSectionCollapsed(id, open)
    );
  return (
    <Show when={showTeam() || ownSources().length > 0}>
      <CollapsibleSection.Root
        sectionId="calendars"
        sectionLabel={t('calendar.calendars')}
        open={isGroupOpen('calendars')}
        onOpenChange={(open) => setGroupOpen('calendars', open)}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span class="min-w-0 truncate">{t('calendar.calendars')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <SourceControls
            ref={tourTarget(CALENDAR_TOUR.sources)}
            sources={ownSources()}
            isVisible={calendarView.isSourceVisible}
            onVisibilityChange={calendarView.setSourceVisibility}
            onGroupVisibilityChange={calendarView.setSourcesVisibility}
            onColorChange={setCalendarColor}
            isGroupOpen={(key) => isGroupOpen(`account:${key}`)}
            onGroupOpenChange={(key, open) =>
              setGroupOpen(`account:${key}`, open)
            }
          />
          <Show when={showTeam()}>
            <CalendarTeamOooSources
              members={members()}
              open={isGroupOpen(TEAM_OOO_SOURCE_ID)}
              onOpenChange={(open) => setGroupOpen(TEAM_OOO_SOURCE_ID, open)}
            />
          </Show>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}

const UPCOMING_SHOWN_MAX = 10;

function windowDateLabel(window: TeamOooWindow): string {
  const lastDay = new Date(window.end.getTime() - 1);
  return window.start.toDateString() === lastDay.toDateString()
    ? window.start.toLocaleDateString(formatLocale(), {
        weekday: 'short',
        month: 'short',
        day: 'numeric',
      })
    : new Intl.DateTimeFormat(formatLocale(), {
        month: 'short',
        day: 'numeric',
      }).formatRange(window.start, lastDay);
}

function TeamOooSkeleton() {
  return (
    <Skeleton.Root
      label={t('calendar.loadingTeamTimeOff')}
      class="flex flex-col gap-0.5"
    >
      <For each={[0, 1, 2]}>
        {() => <Skeleton.Box radius="lg" class="h-8 w-full" />}
      </For>
    </Skeleton.Root>
  );
}

export function TeamOooUpcomingList(
  props: { memberIds?: ReadonlySet<string> } = {}
) {
  const navigation = useCalendarNavigation();
  const shell = useViewShell();
  const upcoming = useUpcomingTeamOoo();
  const windows = createMemo(() =>
    upcoming
      .windows()
      .filter(
        (window) =>
          props.memberIds === undefined || props.memberIds.has(window.ownerId)
      )
  );
  const rows = createMemo(() => teamOooRows(windows()));
  const calendarView = useCalendarView();
  const calendarFocus = useCalendarFocus();
  // A series row stands for every occurrence, so any of them open marks it.
  const isActive = (row: TeamOooRow<TeamOooWindow>) => {
    const selected = calendarView.selectedEvent();
    if (!row.repeats) return selected?.id === row.next.event.id;
    return (
      selected?.teamProjection?.ownerId === row.next.ownerId &&
      selected.eventId === row.next.eventId
    );
  };
  const repeatLabel = (row: TeamOooRow<TeamOooWindow>) =>
    row.repeats ? eventRecurrenceDescription(row.next.event) : undefined;
  const openWindow = (
    window: TeamOooWindow,
    row: HTMLElement,
    keyboard: boolean
  ) => {
    const openOnRow = () =>
      calendarView.selectEvent(
        window.event,
        row,
        'agenda',
        keyboard ? { focus: true } : undefined
      );
    navigation.gotoDate(window.start);
    // With the overlay on, the absence also renders on the grid: open it on
    // its chip once the page shows it, as a navigation request does, so the
    // card never opens on the row and then jumps to the chip.
    if (isCalendarEventVisible(window.event, calendarView.isSourceVisible)) {
      calendarFocus.focusOccurrence(
        {
          eventId: window.eventId,
          occurrenceKey: window.occurrenceKey,
          date: window.start,
          ...(keyboard ? { focus: true } : {}),
        },
        openOnRow
      );
    } else {
      openOnRow();
    }
    if (shell.aside.isOverlay()) shell.aside.collapse();
  };
  // Row elements by row key, for a request to open one of them.
  const rowElements = new Map<string, HTMLElement>();
  // The grid opens what the overlay shows; only this list shows an absence
  // the overlay hides, so a request to reopen one opens it on its row. A
  // series row stands for every occurrence, so the card opens on it.
  createEffect(() => {
    const target = calendarFocus.pendingTarget();
    if (!target?.inPlace) return;
    const window = windows().find(
      (window) =>
        window.eventId === target.eventId &&
        window.occurrenceKey === target.occurrenceKey
    );
    if (
      !window ||
      isCalendarEventVisible(window.event, calendarView.isSourceVisible)
    )
      return;
    const row = rows().find((row) =>
      row.repeats
        ? row.next.ownerId === window.ownerId &&
          row.next.eventId === window.eventId
        : row.next.event.id === window.event.id
    );
    const element = row && rowElements.get(row.key);
    if (!element?.isConnected) return;
    calendarFocus.consume(target.requestId);
    calendarView.selectEvent(
      window.event,
      element,
      'agenda',
      target.focus ? { focus: true } : undefined
    );
  });
  // The choice outlives count changes: a list that shrinks to the cap and grows
  // again comes back the way the person left it.
  const [expanded, setExpanded] = createSignal(false);
  const hiddenCount = () => rows().length - UPCOMING_SHOWN_MAX;
  const shownRows = () =>
    expanded() ? rows() : rows().slice(0, UPCOMING_SHOWN_MAX);
  let rowList: HTMLDivElement | undefined;
  const toggleExpanded = (toggle: HTMLElement) => {
    const anchor = calendarView.selectedEventAnchor();
    const anchoredToRow = anchor !== undefined && rowList?.contains(anchor);
    setExpanded((value) => !value);
    // Show less can remove the row an open card is anchored to; a pointer
    // press closes the card as an outside interaction, Enter does not.
    if (anchoredToRow && !anchor.isConnected) calendarView.closeEventDetails();
    // The section is last in the sidebar, so the longer list pushes this
    // focused control below the fold. Its margin keeps the sidebar's bottom
    // inset below it.
    toggle.scrollIntoView({ block: 'nearest' });
  };

  return (
    <div class="flex flex-col gap-0.5">
      <Switch>
        <Match when={upcoming.isPending()}>
          <TeamOooSkeleton />
        </Match>
        <Match when={windows().length === 0 && !upcoming.isError()}>
          <span class="px-2 py-1 text-xs text-ink-muted">
            {t('calendar.noSharedTimeOff')}
          </span>
        </Match>
        <Match when={windows().length > 0}>
          <div
            ref={rowList}
            class={cn(
              'flex flex-col gap-0.5',
              expanded() && hiddenCount() > 0 && 'max-h-120 overflow-y-auto'
            )}
          >
            <Key each={shownRows()} by={(row) => row.key}>
              {(row) => (
                <button
                  ref={(element) => {
                    const key = row().key;
                    rowElements.set(key, element);
                    onCleanup(() => {
                      if (rowElements.get(key) === element)
                        rowElements.delete(key);
                    });
                  }}
                  type="button"
                  class={cn(
                    'flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs',
                    isActive(row()) ? 'bg-active' : 'hover:bg-hover'
                  )}
                  aria-current={isActive(row()) ? 'true' : undefined}
                  onClick={(event) =>
                    openWindow(
                      row().next,
                      event.currentTarget,
                      isKeyboardActivation(event)
                    )
                  }
                >
                  <UserIcon
                    id={row().next.ownerId}
                    size="md"
                    suppressClick
                    showTooltip={false}
                  />
                  <span class="flex min-w-0 flex-1 flex-col">
                    <span class="flex w-full items-baseline gap-2">
                      <span class="min-w-0 flex-1 truncate text-ink">
                        {row().next.name}
                      </span>
                      <span class="shrink-0 text-ink-muted">
                        {windowDateLabel(row().next)}
                      </span>
                    </span>
                    <Show when={row().next.title}>
                      <span class="w-full truncate text-ink-muted">
                        {row().next.title}
                      </span>
                    </Show>
                    <Show when={repeatLabel(row())}>
                      {(label) => (
                        <span class="w-full truncate text-ink-muted">
                          {label()}
                        </span>
                      )}
                    </Show>
                  </span>
                </button>
              )}
            </Key>
          </div>
          <Show when={hiddenCount() > 0}>
            <Button
              variant="ghost"
              size="xs"
              class="self-start scroll-mb-(--sidebar-content-inset)"
              aria-expanded={expanded()}
              onClick={(event) => toggleExpanded(event.currentTarget)}
            >
              {expanded()
                ? t('common.showLess')
                : t('calendar.moreEvents', { count: hiddenCount() })}
            </Button>
          </Show>
        </Match>
      </Switch>
      <Show when={upcoming.isError()}>
        <span role="alert" class="px-2 py-1 text-xs text-ink-muted">
          {t('calendar.timeOffLoadFailed')}
        </span>
      </Show>
    </div>
  );
}

function CalendarTeamOooSources(props: {
  members: TeamWithMembers['members'];
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const calendarView = useCalendarView();
  const [configureOpen, setConfigureOpen] = createSignal(false);
  let configureTrigger: HTMLButtonElement | undefined;
  const selected = calendarView.teamOooMemberIds;
  const inlineMembers = createMemo(() => {
    const focused = calendarView.selectedEvent()?.teamProjection?.ownerId;
    return props.members
      .filter((member) => selected().has(member.user_id))
      .sort(
        (left, right) =>
          Number(right.user_id === focused) - Number(left.user_id === focused)
      )
      .slice(0, 5);
  });
  const choice = useTeamOooMemberChoice();
  const changeOpen = (open: boolean) => {
    const interaction = beginInteraction('calendar.team.configure');
    try {
      setConfigureOpen(open);
    } finally {
      interaction.end();
    }
  };

  return (
    <div class="min-w-0">
      <div class="relative min-w-0">
        <Checkbox
          size="md"
          checked={calendarView.isSourceVisible(TEAM_OOO_SOURCE_ID)}
          onChange={(visible) =>
            calendarView.setSourceVisibility(TEAM_OOO_SOURCE_ID, visible)
          }
          class="flex h-(--sidebar-row-height) w-full min-w-0 gap-3 rounded-lg px-(--sidebar-item-inset) pr-9 text-sm text-ink-muted hover:bg-hover hover:text-ink"
        >
          <Checkbox.Control />
          <Checkbox.Label class="flex min-w-0 flex-1 items-center gap-2 font-medium">
            <CalendarSwatch color="var(--color-ink-muted)" />
            <span class="min-w-0 truncate">
              {t('calendar.teamOutOfOffice')}
            </span>
          </Checkbox.Label>
        </Checkbox>
        <span class="absolute right-(--sidebar-action-inset) top-1/2 flex -translate-y-1/2">
          <ViewSidebar.Control
            aria-label={t(
              props.open ? 'calendar.collapseGroup' : 'calendar.expandGroup',
              { name: t('calendar.teamOutOfOffice') }
            )}
            aria-expanded={props.open}
            onClick={() => props.onOpenChange(!props.open)}
          >
            <CaretDownIcon
              class="size-3 -rotate-90 transition-transform"
              classList={{ 'rotate-0': props.open }}
            />
          </ViewSidebar.Control>
        </span>
      </div>
      <ViewSidebar.Branch open={props.open}>
        <div class="flex min-w-0 flex-col gap-(--sidebar-row-gap)">
          <Key each={inlineMembers()} by={(member) => member.user_id}>
            {(member) => (
              <Checkbox
                size="md"
                checked
                disabled={!calendarView.isSourceVisible(TEAM_OOO_SOURCE_ID)}
                onChange={(visible) => {
                  calendarView.setSourceVisibility(
                    teamOooSourceId(member().user_id),
                    visible
                  );
                  configureTrigger?.focus({ preventScroll: true });
                }}
                class="flex h-(--sidebar-row-height) w-full min-w-0 gap-3 rounded-lg px-(--sidebar-item-inset) text-sm text-ink-muted hover:bg-hover hover:text-ink"
              >
                <Checkbox.Control />
                <UserIcon
                  id={member().user_id}
                  size="sm"
                  suppressClick
                  showTooltip={false}
                />
                <Checkbox.Label class="min-w-0 flex-1 truncate">
                  {getDisplayName(tryMacroId(member().user_id)) ||
                    member().user_id}
                </Checkbox.Label>
              </Checkbox>
            )}
          </Key>
        </div>
        <Popover
          open={configureOpen()}
          onOpenChange={changeOpen}
          placement="right-start"
          modal={false}
        >
          <Popover.Trigger
            as={ViewSidebar.Item}
            ref={configureTrigger}
            aria-label={t('calendar.configureTeamCalendars')}
          >
            <ViewSidebar.Icon>
              <GearIcon class="size-3.5" />
            </ViewSidebar.Icon>
            <span class="min-w-0 flex-1 truncate">
              {t('calendar.configureTeam')}
            </span>
            <span class="text-xs text-ink-muted">{selected().size}</span>
          </Popover.Trigger>
          <Show when={configureOpen()}>
            <TeamOooMemberPopoverContent
              choice={choice}
              onClose={() => changeOpen(false)}
              onPointerDownOutside={closeMenuWithoutCreatingEvent}
            />
          </Show>
        </Popover>
        <Show when={selected().size > 0}>
          <h3 class="px-(--sidebar-item-inset) pt-2 text-xs text-ink-muted">
            {t('calendar.teamUpcoming')}
          </h3>
          <TeamOooUpcomingList memberIds={selected()} />
        </Show>
      </ViewSidebar.Branch>
    </div>
  );
}

function DesktopCalendarSidebar() {
  const shell = useViewShell();
  const composerHost = useCalendarComposerHost();
  const closeOverlay = () => {
    if (shell.aside.isOverlay()) shell.aside.collapse();
  };

  return (
    <ViewSidebar.Root
      aria-label={t('calendar.navigation')}
      reorderId="calendar"
      data-calendar-sidebar=""
      class={composerHost?.drag()?.state.active ? 'invisible' : undefined}
    >
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton />
          <ViewSidebar.Title>{t('nav.calendar')}</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <ViewSidebar.Primary>
        <CalendarCreateMenu
          restoreFocus={!composerHost?.sessions.state.session}
          presentation="sidebar"
        >
          <CalendarCreateEventItem onSelect={closeOverlay} />
          <CalendarCreateCallItem onSelect={closeOverlay} />
          <CalendarCreateBookingLinkItem onSelect={closeOverlay} />
        </CalendarCreateMenu>
      </ViewSidebar.Primary>
      <ViewSidebar.Content class="pt-2">
        {/* This content starts 0.5rem under New, half the usual inset. */}
        <SidebarRoutineSuggestions surface="calendar" class="pt-2" />
        <ViewSidebar.Nav
          aria-label={t('calendar.watchTutorial')}
          class="empty:hidden"
        >
          <TutorialSidebarItem
            tutorial="calendar"
            wording={CALENDAR_TUTORIAL_WORDING}
          />
        </ViewSidebar.Nav>
        <ViewSidebar.Section
          id="month"
          label={t('calendar.monthCalendar')}
          headerless
        >
          <CalendarMiniCalendar />
        </ViewSidebar.Section>
        <CalendarTasksSection />
        <CalendarBookingLinksSection />
        <UpcomingEventsSection />
        <CalendarSourcesSection />
      </ViewSidebar.Content>
      {/* Outside the scrolling list, so a long list never slides it under Settings. */}
      <ConnectCalendarsPromotion class="px-(--sidebar-gutter) pt-2" />
      <ViewSidebar.Footer class="border-0 touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+0.75rem)]">
        <ViewSidebar.Nav aria-label={t('calendar.tools')}>
          <CalendarSettingsDropdown sidebar />
        </ViewSidebar.Nav>
      </ViewSidebar.Footer>
    </ViewSidebar.Root>
  );
}

export function CalendarSidebar() {
  return (
    <Show when={isTouchDevice()} fallback={<DesktopCalendarSidebar />}>
      <MobileCalendarSidebar />
    </Show>
  );
}

import {
  useViewShell,
  ViewNavigationControls,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { CalendarViewTabs } from '@app/features/calendar/components/CalendarViewTabs';
import { MonthYearPickerPopover } from '@app/features/calendar/components/month-picker/MonthPickerPopover';
import { PeriodSelector } from '@app/features/calendar/components/PeriodSelector';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import {
  calendarMonthTarget,
  calendarTitleDate,
} from '@app/features/calendar/core/page-range';
import { useCalendarHotkeys } from '@app/features/calendar/hooks/use-calendar-hotkeys';
import { useCalendarSearchUiFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { createLocalToday } from '@app/features/calendar/primitives/create-local-today';
import {
  calendarMonthLabel,
  calendarPeriodLabel,
} from '@app/features/calendar/utils/calendar-label';
import { CalendarSchedulingActions } from '@app/features/scheduling/calendar-actions';
import { formatLocale, t } from '@app/lib/i18n';
import { useNavigate } from '@app/lib/split-router';
import { beginInteraction } from '@app/observability/flow';
import { calendarSearchRoute } from '@app/routes/routes';
import { createSizeBreakpoints } from '@app/util/create-size-breakpoints';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import CalendarBlankIcon from '@icon/system/regular/calendar-blank.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, ButtonGroup, cn } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  createMemo,
  createSignal,
  type JSX,
  Match,
  onCleanup,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { CALENDAR_TOUR } from '../tour';
import { MonthDrawer } from '../views/mobile/month-drawer';
import {
  CalendarCreateBookingLinkItem,
  CalendarCreateCallItem,
  CalendarCreateEventItem,
} from './CalendarCreateItems';
import { CalendarCreateMenu } from './CalendarCreateMenu';
import { CalendarSearch } from './CalendarSearch';
import './header.css';
import { MonthTitleWidth, monthTitlesOfYear } from './month-title-width';

const TODAY_BUTTON_SIZES = {
  touch: 'icon-md',
  date: 'icon-md',
  label: 'md',
} as const;

export function Header(props: {
  presentation: 'workspace' | 'preview';
  leading?: JSX.Element;
}) {
  const panel = useSplitPanelOrThrow();
  const navigate = useNavigate();
  const searchEnabled = useCalendarSearchUiFlag();
  const composerHost = useCalendarComposerHost();
  // Inline previews use the host's shell, not Calendar's sidebar state.
  const shell = props.presentation === 'workspace' ? useViewShell() : undefined;
  const navigation = useCalendarNavigation();
  const calendarView = useCalendarView();
  const initialDate = new Date();
  const [headerElement, setHeaderElement] = createSignal<HTMLElement>();
  const paneSize = createElementSize(() =>
    props.presentation === 'preview'
      ? headerElement()?.parentElement
      : headerElement()?.closest<HTMLElement>('[data-view-shell-main]')
  );
  // Collapse by pane width, including inline previews with their own shell.
  const breakpoints = createSizeBreakpoints(
    () => paneSize.width ?? 0,
    () => ({
      fullHeader: { min: 760 },
      labeledBooking: { min: 1180 },
      labeledActions: { min: 860 },
      fullTitle: { min: 420 },
      titleWithYear: { min: 340 },
      inlineSearch: { min: 1040 },
    })
  );
  const isCompactHeader = () => !breakpoints.fullHeader();
  const searchOverlaysControls = () => !breakpoints.inlineSearch();
  const today = createLocalToday();
  const [searchExpanded, setSearchExpandedInternal] = createSignal(false);
  // A pane too narrow for one row wraps the actions below the date controls;
  // there an open Search takes a row of its own instead of covering them.
  const [periodControls, setPeriodControls] = createSignal<HTMLElement>();
  const periodTourTarget = tourTarget(CALENDAR_TOUR.period);
  const [leadingControls, setLeadingControls] = createSignal<HTMLElement>();
  const periodControlsSize = createElementSize(periodControls);
  const leadingControlsSize = createElementSize(leadingControls);
  const wrapped = () =>
    (periodControlsSize.height ?? 0) > (leadingControlsSize.height ?? 0) * 1.5;
  const searchOnOwnRow = () =>
    searchOverlaysControls() && searchExpanded() && wrapped();
  const searchCoversControls = () =>
    searchOverlaysControls() && searchExpanded() && !wrapped();
  const [searchPopupReady, setSearchPopupReady] = createSignal(false);
  let searchExpansionTimer: number | undefined;
  const clearSearchExpansionTimer = () => {
    if (searchExpansionTimer !== undefined) {
      clearTimeout(searchExpansionTimer);
      searchExpansionTimer = undefined;
    }
  };
  const finishSearchExpansion = () => {
    clearSearchExpansionTimer();
    setSearchPopupReady(searchExpanded());
  };
  const setSearchExpanded = (expanded: boolean) => {
    clearSearchExpansionTimer();
    setSearchPopupReady(false);
    setSearchExpandedInternal(expanded);
    if (!expanded) return;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      finishSearchExpansion();
      return;
    }
    // Let the popup fade in as the 200ms width transition settles.
    searchExpansionTimer = window.setTimeout(finishSearchExpansion, 140);
  };
  const handleSearchTransitionEnd = (event: TransitionEvent) => {
    if (
      event.target === event.currentTarget &&
      event.propertyName === 'width'
    ) {
      finishSearchExpansion();
    }
  };
  onCleanup(clearSearchExpansionTimer);
  const [monthPicker, setMonthPicker] = createStore({
    open: false,
    focusGoToDate: false,
  });
  const goToDate = () => setMonthPicker({ open: true, focusGoToDate: true });
  const selectDate = (date: Date) => {
    const interaction = beginInteraction('calendar.date.jump');
    try {
      setMonthPicker({ open: false, focusGoToDate: false });
      navigation.navigateToDate(date);
    } finally {
      interaction.end();
    }
  };
  const pageOptions = () => ({
    weekStartsOn: calendarView.displaySettings.weekStartsOn,
    showWeekends: calendarView.displaySettings.showWeekends,
  });
  const chooseMonth = (date: Date) =>
    selectDate(
      calendarMonthTarget(date, navigation.periodView(), pageOptions())
    );
  useCalendarHotkeys({
    scopeId: panel.splitHotkeyScope,
    changeView: navigation.changeView,
    previousPeriod: navigation.previousPeriod,
    nextPeriod: navigation.nextPeriod,
    navigateToToday: navigation.navigateToToday,
    goToDate,
  });

  const currentDate = createMemo(() =>
    calendarTitleDate(
      navigation.navigationDate() ?? initialDate,
      navigation.periodView(),
      pageOptions()
    )
  );
  const periodLabel = createMemo(() => {
    const period = calendarView.displaySettings.periodView;
    return calendarPeriodLabel(
      period === 'agenda' ? 'timeGridWeek' : period
    ).toLowerCase();
  });
  const isNarrow = () => shell?.aside.isCollapsed() ?? true;
  const formatTitle = (date: Date) => {
    if (breakpoints.fullTitle()) return calendarMonthLabel(date);
    return new Intl.DateTimeFormat(formatLocale(), {
      month: 'short',
      ...(breakpoints.titleWithYear() ? { year: 'numeric' as const } : {}),
    }).format(date);
  };
  const title = () => formatTitle(currentDate());
  const titleYear = createMemo(() => currentDate().getFullYear());
  const titleWidthLabels = createMemo(() =>
    monthTitlesOfYear(titleYear(), formatTitle)
  );
  const usesTouchHeader = () => isTouchDevice();
  function TouchHeader(props: ParentProps) {
    return (
      <Show when={shell} fallback={props.children}>
        {/* Floats over the pane, which reserves its measured height. */}
        <ViewShell.TopBar
          touch
          navigation={
            <ViewSidebar.Toggle action="expand" presentation="pill" />
          }
        >
          {props.children}
        </ViewShell.TopBar>
      </Show>
    );
  }
  function TouchHeaderLeft(props: ParentProps) {
    return (
      <Show
        when={shell}
        fallback={<SplitHeaderLeft>{props.children}</SplitHeaderLeft>}
      >
        <div class="flex min-w-0 shrink items-center">{props.children}</div>
      </Show>
    );
  }
  function TouchHeaderRight(props: ParentProps) {
    return (
      <Show
        when={shell}
        fallback={<SplitHeaderRight>{props.children}</SplitHeaderRight>}
      >
        <div class="ml-auto flex min-w-0 shrink-0 items-center gap-2">
          {props.children}
        </div>
      </Show>
    );
  }
  const createItems = () => (
    <>
      <CalendarCreateEventItem />
      <CalendarCreateCallItem />
      <CalendarCreateBookingLinkItem />
    </>
  );
  const headerCreateMenu = () => (
    <CalendarCreateMenu
      presentation="toolbar"
      restoreFocus={!composerHost?.sessions.state.session}
    >
      {createItems()}
    </CalendarCreateMenu>
  );

  const previous = () => {
    return (
      <ButtonGroup.Button
        aria-label={`Previous ${periodLabel()}`}
        tooltip={{
          content: `Previous ${periodLabel()}`,
          hotkey: TOKENS.calendar.period.previous,
        }}
        variant="ghost"
        size="icon-md"
        class="border-transparent bg-transparent"
        onClick={navigation.previousPeriod}
      >
        <CaretLeftIcon class="size-4" />
      </ButtonGroup.Button>
    );
  };
  const next = () => {
    return (
      <ButtonGroup.Button
        aria-label={`Next ${periodLabel()}`}
        tooltip={{
          content: `Next ${periodLabel()}`,
          hotkey: TOKENS.calendar.period.next,
        }}
        variant="ghost"
        size="icon-md"
        class="border-transparent bg-transparent"
        onClick={navigation.nextPeriod}
      >
        <CaretRightIcon class="size-4" />
      </ButtonGroup.Button>
    );
  };
  const todayButton = (presentation: 'touch' | 'date' | 'label') => {
    const touch = presentation === 'touch';
    const dateOnly = presentation === 'date';
    return (
      <Button
        aria-label="Go to today"
        tooltip={{
          content: 'Go to today',
          hotkey: TOKENS.calendar.period.today,
        }}
        variant={touch ? 'ghost' : 'secondary'}
        size={TODAY_BUTTON_SIZES[presentation]}
        finish={touch ? 'island' : undefined}
        onClick={navigation.navigateToToday}
      >
        <Show when={touch} fallback={dateOnly ? today().getDate() : 'Today'}>
          <span
            class="relative size-6 shrink-0 pointer-events-none"
            aria-hidden="true"
          >
            <CalendarBlankIcon class="size-6" />
            <span class="absolute inset-x-0 top-[42%] text-center text-xxs font-medium leading-none tabular-nums">
              {today().getDate()}
            </span>
          </span>
        </Show>
      </Button>
    );
  };
  return (
    <Switch>
      <Match when={usesTouchHeader()}>
        <TouchHeader>
          <TouchHeaderLeft>
            <HeaderIsland class="min-w-0 shrink px-1">
              <MonthDrawer month={currentDate()} pageOptions={pageOptions()} />
            </HeaderIsland>
          </TouchHeaderLeft>

          <TouchHeaderRight>
            {todayButton('touch')}
            <Show when={searchEnabled()}>
              <Button
                variant="ghost"
                size="icon-md"
                finish="island"
                aria-label={t('calendar.searchEvents')}
                onClick={() =>
                  fireAndForget(
                    navigate({ route: calendarSearchRoute }),
                    'calendar-search'
                  )
                }
              >
                <SearchIcon class="size-6 shrink-0" />
              </Button>
            </Show>
          </TouchHeaderRight>
        </TouchHeader>
      </Match>
      <Match when={!usesTouchHeader()}>
        <ViewShell.TopBar
          ref={setHeaderElement}
          navigation={false}
          class={cn(
            'h-auto min-h-12 gap-2 py-2 [--view-search-height:2rem]',
            !breakpoints.fullTitle() && 'gap-1'
          )}
        >
          <div
            class="relative flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2 @max-[420px]/split-header:gap-1"
            data-calendar-period-controls=""
            ref={(element) => {
              setPeriodControls(element);
              periodTourTarget(element);
            }}
            onClick={() => setSearchExpanded(false)}
          >
            {/* The title stays beside the date controls, sized to the widest
                month: the actions wrap below once it no longer fits beside
                them, and the title truncates only when it can't fit there.
                Every row ends at the right edge, Search included when it
                wraps alone; the unit's margin keeps it at the left. */}
            <div class="mr-auto flex min-w-0 items-center gap-2 @max-[420px]/split-header:gap-1">
              <div
                ref={setLeadingControls}
                class="flex min-w-0 shrink-0 items-center gap-2 @max-[420px]/split-header:gap-1"
                classList={{
                  invisible: searchCoversControls(),
                  'pointer-events-none': searchCoversControls(),
                }}
              >
                <ViewNavigationControls size="icon-md" />
                {props.leading}
                <HeaderActionGroup label="Calendar navigation" size="md">
                  {previous()}
                  {next()}
                </HeaderActionGroup>
                {todayButton(breakpoints.labeledActions() ? 'label' : 'date')}
              </div>
              <h1
                class="grid min-w-0 grid-cols-[minmax(0,max-content)] overflow-hidden"
                classList={{
                  invisible: searchCoversControls(),
                  'pointer-events-none': searchCoversControls(),
                }}
              >
                <MonthTitleWidth labels={titleWidthLabels()} />
                <span class="col-start-1 row-start-1 flex min-w-0">
                  <MonthYearPickerPopover
                    value={currentDate()}
                    open={monthPicker.open}
                    focusGoToDate={monthPicker.focusGoToDate}
                    onOpenChange={(open) =>
                      setMonthPicker({ open, focusGoToDate: false })
                    }
                    onChange={chooseMonth}
                    onGoToDate={selectDate}
                    showGoToDateHotkey
                    triggerSize="md"
                  >
                    <span class="min-w-0 truncate text-xl font-semibold text-ink tabular-nums">
                      {title()}
                    </span>
                    <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
                  </MonthYearPickerPopover>
                </span>
              </h1>
            </div>
            <div
              class="ml-auto flex shrink-0 items-center gap-2 @max-[420px]/split-header:gap-1"
              classList={{
                invisible: searchCoversControls(),
                'pointer-events-none': searchCoversControls(),
              }}
            >
              <span
                class="calendar-header-booking"
                data-compact={!breakpoints.labeledBooking()}
              >
                <CalendarSchedulingActions
                  compact
                  iconOnly={!breakpoints.labeledBooking()}
                />
              </span>
              <Show
                when={!isCompactHeader()}
                fallback={
                  <HeaderActionGroup label="Calendar view" size="md">
                    <PeriodSelector isNarrow={isNarrow()} compact grouped />
                  </HeaderActionGroup>
                }
              >
                <CalendarViewTabs
                  value={navigation.periodView()}
                  onChange={navigation.changeView}
                />
              </Show>
              <span
                class="calendar-header-create"
                data-compact={!breakpoints.labeledActions()}
              >
                {headerCreateMenu()}
              </span>
            </div>
            <Show when={searchEnabled()}>
              <div
                data-calendar-header-search=""
                class={cn(
                  'relative h-8 shrink-0',
                  searchOverlaysControls() ? 'w-8' : 'w-52',
                  searchOnOwnRow() && 'w-full basis-full'
                )}
                onTransitionEnd={handleSearchTransitionEnd}
                onClick={(event) => event.stopPropagation()}
              >
                <div
                  class={cn(
                    'h-8',
                    searchCoversControls() &&
                      'absolute right-0 top-0 transition-[width] duration-200 ease-out motion-reduce:transition-none'
                  )}
                  style={
                    searchOverlaysControls() && !searchOnOwnRow()
                      ? {
                          width: searchExpanded()
                            ? 'min(100cqw, 28rem)'
                            : '2rem',
                        }
                      : undefined
                  }
                >
                  <CalendarSearch
                    compact={searchOverlaysControls()}
                    expanded={
                      searchOverlaysControls() ? searchExpanded() : undefined
                    }
                    popupReady={!searchOverlaysControls() || searchPopupReady()}
                    onExpand={() => setSearchExpanded(true)}
                    onOpenChange={setSearchExpanded}
                    onDismiss={
                      searchOverlaysControls()
                        ? () => setSearchExpanded(false)
                        : undefined
                    }
                  />
                </div>
              </div>
            </Show>
          </div>
        </ViewShell.TopBar>
      </Match>
    </Switch>
  );
}

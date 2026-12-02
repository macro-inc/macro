import 'fake-indexeddb/auto';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CalendarMainSkeleton } from '../views/CalendarMainSkeleton';
import { Header } from './Header';

type SearchProps = {
  expanded?: boolean;
  compact?: boolean;
  onOpenChange?: (open: boolean) => void;
};
const state = vi.hoisted(() => ({
  touch: false,
  sidebarHidden: false,
  searchEnabled: true,
  previous: vi.fn(),
  next: vi.fn(),
  today: vi.fn(),
  navigateToDate: vi.fn(),
  changeView: vi.fn(),
  width: (): number => 1200,
  headerWidth: (): number => 1200,
  navigate: vi.fn(() => Promise.resolve()),
  date: new Date(2026, 9, 20),
  showWeekends: true,
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  useNavigate: () => state.navigate,
}));
vi.mock('@app/routes/routes', () => ({
  calendarSearchRoute: { id: 'view-calendar-search', path: 'calendar/search' },
}));
vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarSearchUiFlag: () => () => state.searchEnabled,
}));

vi.mock('@ui', async () => ({
  Button: (await import('@app/components/ui/components/Button')).Button,
  Dropdown: (await import('@app/components/ui/components/Dropdown')).Dropdown,
  ButtonGroup: (await import('@app/components/ui/components/ButtonGroup'))
    .ButtonGroup,
  Layer: (await import('@app/components/ui/components/Layer')).Layer,
  Tabs: (await import('@app/components/ui/components/Tabs')).Tabs,
  Input: (await import('@app/components/ui/components/Input')).Input,
  InputGroup: (await import('@app/components/ui/components/InputGroup'))
    .InputGroup,
  Hotkey: (await import('@app/components/ui/components/Hotkey')).Hotkey,
  cn: (await import('@app/components/ui/utils/classname')).cn,
}));
vi.mock('@app/components/view-shell', async () => ({
  useViewShell: () => ({
    aside: { isCollapsed: () => state.sidebarHidden, isOverlay: () => false },
    breakpoints: { narrow: () => false },
  }),
  ViewSidebar: { Toggle: () => <button>Show sidebar</button> },
  ViewNavigationControls: () =>
    state.sidebarHidden ? <button>Show navigation</button> : null,
  ViewShell: {
    TopBar: (await import('@app/components/view-shell/ViewShell')).ViewShell
      .TopBar,
    TopBarIsland: (props: { children: JSX.Element }) => (
      <div>{props.children}</div>
    ),
  },
}));
vi.mock('@app/components/view-shell/ViewSkeleton', async (importOriginal) => {
  const { ViewSkeleton } =
    await importOriginal<
      typeof import('@app/components/view-shell/ViewSkeleton')
    >();
  return {
    ViewSkeleton: {
      ...ViewSkeleton,
      Main: (props: { children: JSX.Element }) => <main>{props.children}</main>,
    },
  };
});
vi.mock(
  '@components/app/split-layout/components/SplitHeaderContextMenu',
  () => ({
    SplitHeaderContextMenu: (props: { children: JSX.Element }) => (
      <div style={{ display: 'contents' }}>{props.children}</div>
    ),
  })
);
vi.mock('@app/components/view-shell/ViewNavigationControls', () => ({
  ViewNavigationControls: () => null,
  ViewSidebarCloseButton: () => null,
  ViewSidebarToggle: () => null,
}));
vi.mock('@app/components/view-shell/tour', () => ({
  VIEW_SHELL_TOUR: { topBar: 'view-top-bar' },
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ splitHotkeyScope: {} }),
}));
vi.mock('@components/app/split-layout/components/SplitHeader', () => ({
  SplitHeaderLeft: (props: { children: JSX.Element }) => <>{props.children}</>,
  SplitHeaderRight: (props: { children: JSX.Element }) => <>{props.children}</>,
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => state.touch,
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => state.touch }));
vi.mock('@app/features/calendar/context/calendar-navigation-context', () => ({
  useCalendarNavigation: () => ({
    navigationDate: () => state.date,
    previousPeriod: state.previous,
    nextPeriod: state.next,
    navigateToToday: state.today,
    changeView: state.changeView,
    periodView: () => 'timeGridWeek',
    navigateToDate: state.navigateToDate,
  }),
}));
vi.mock('@app/features/calendar/components/CalendarViewContext', () => ({
  useCalendarView: () => ({
    displaySettings: {
      periodView: 'timeGridWeek',
      weekStartsOn: 0,
      get showWeekends() {
        return state.showWeekends;
      },
    },
  }),
}));
vi.mock('@app/features/calendar/hooks/use-calendar-hotkeys', () => ({
  useCalendarHotkeys: () => {},
}));
vi.mock('@solid-primitives/resize-observer', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@solid-primitives/resize-observer')
  >()),
  createElementSize: (target: () => HTMLElement | undefined) => ({
    get width() {
      return target()?.hasAttribute('data-calendar-period-controls')
        ? state.headerWidth()
        : state.width();
    },
    height: 60,
  }),
}));
vi.mock('../views/mobile/month-drawer', () => ({
  MonthDrawer: (props: { month: Date }) => (
    <button data-month={props.month.toDateString()}>Choose month</button>
  ),
}));
vi.mock('@app/features/calendar/components/PeriodSelector', () => ({
  PeriodSelector: () => <button>Choose calendar view</button>,
}));
vi.mock('@app/features/calendar/components/CalendarSettingsDropdown', () => ({
  CalendarSettingsDropdown: () => <button>Calendar settings</button>,
}));
vi.mock('@app/features/calendar/availability/CopyAvailabilityButton', () => ({
  CopyAvailabilityButton: () => null,
}));
vi.mock('@app/features/scheduling/calendar-actions', () => ({
  CalendarSchedulingActions: () => <button>Booking links</button>,
}));
vi.mock('./CalendarSearch', () => ({
  CalendarSearch: (props: SearchProps) => (
    <button
      data-expanded={props.expanded}
      data-compact={props.compact}
      onClick={() => props.onOpenChange?.(true)}
      onBlur={() => props.onOpenChange?.(false)}
    >
      Search events
    </button>
  ),
}));
vi.mock('./CalendarCreateItems', () => ({
  CalendarCreateEventItem: () => null,
  CalendarCreateCallItem: () => null,
  CalendarCreateBookingLinkItem: () => null,
}));
vi.mock('@ui/components/Tour', () => ({ tourTarget: () => () => {} }));
vi.mock('../tour', () => ({
  CALENDAR_TOUR: {
    sidebarToggle: 'calendar-sidebar',
    period: 'calendar-period',
  },
}));

const resizeObservers = new Set<HeaderResizeObserver>();

class HeaderResizeObserver implements ResizeObserver {
  readonly targets = new Set<Element>();
  constructor(readonly callback: ResizeObserverCallback) {
    resizeObservers.add(this);
  }
  observe(target: Element) {
    this.targets.add(target);
  }
  unobserve(target: Element) {
    this.targets.delete(target);
  }
  disconnect() {
    resizeObservers.delete(this);
  }
}

// jsdom does not lay out controls. Supply their natural widths, leaving the
// real header and collapse primitive to decide which controls fit.
function headerContentWidth(row: HTMLElement) {
  const today = row.querySelector('[aria-label="Go to today"]');
  const title = row.querySelector('h1')?.textContent ?? '';
  const titleWidth = title.includes('October')
    ? 144
    : title.includes('2026')
      ? 88
      : 48;
  if (!today) {
    const placeholders = row.querySelectorAll(':scope > span');
    const views = Array.from(row.children).find(
      (child) => child.children.length > 1
    );
    return (
      64 +
      (placeholders[1]?.textContent === 'Today' ? 60 : 32) +
      titleWidth +
      (views?.classList.contains('hidden') ? 80 : 300) +
      (placeholders[3]?.textContent ? 84 : 32) +
      40
    );
  }
  const search = row.querySelector('[data-calendar-header-search] button');
  const create = row.querySelector(
    '[aria-label="New event, call, or booking link"]'
  );
  const measured =
    64 +
    (today?.textContent === 'Today' ? 60 : 32) +
    titleWidth +
    (row.querySelector('input[type="radio"]') ? 300 : 80) +
    (create?.getAttribute('data-size') === 'icon-md' ? 32 : 84) +
    (search ? (search.getAttribute('data-compact') === 'true' ? 32 : 208) : 0) +
    40;
  return measured;
}

function resizeHeader() {
  for (const observer of [...resizeObservers]) {
    observer.callback(
      Array.from(observer.targets, (target) => ({
        target,
        contentRect: new DOMRect(0, 0, state.headerWidth(), 32),
        borderBoxSize: [],
        contentBoxSize: [],
        devicePixelContentBoxSize: [],
      })),
      observer
    );
  }
}

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', HeaderResizeObserver);
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(
    function () {
      return state.headerWidth();
    }
  );
  vi.spyOn(HTMLElement.prototype, 'scrollWidth', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-calendar-period-controls')
        ? headerContentWidth(this)
        : 0;
    }
  );
});
afterEach(() => {
  cleanup();
  state.touch = false;
  state.sidebarHidden = false;
  state.searchEnabled = true;
  state.width = () => 1200;
  state.headerWidth = () => 1200;
  resizeObservers.clear();
  vi.restoreAllMocks();
  state.date = new Date(2026, 9, 20);
  state.showWeekends = true;
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  document.documentElement.removeAttribute('data-touch-device');
});

describe('calendar headers', () => {
  it('does not allocate a desktop search lane when its feature flag is off', () => {
    state.searchEnabled = false;
    const { container } = render(() => <Header presentation="workspace" />);
    expect(screen.queryByRole('button', { name: 'Search events' })).toBeNull();
    expect(container.querySelector('[data-calendar-header-search]')).toBeNull();
  });
  it.each([320, 640, 1280])(
    'renders the real month/year trigger at desktop width %i',
    async (width) => {
      vi.stubGlobal('scrollTo', vi.fn());
      state.width = () => width;
      state.headerWidth = () => width;
      document.documentElement.setAttribute('data-touch-device', 'false');
      render(() => <Header presentation="workspace" />);
      resizeHeader();
      const label = width < 340 ? 'Oct' : 'October 2026';
      const heading = screen.getByRole('heading', { name: label });
      const topBar = heading.closest('[data-view-shell-top-bar]');
      expect(topBar?.classList.contains('@container/split-header')).toBe(true);
      expect(topBar?.classList.contains('@container/calendar-toolbar')).toBe(
        false
      );
      const trigger = screen.getByRole('button', { name: 'Choose month' });
      expect(heading.contains(trigger)).toBe(true);
      expect(trigger.textContent).toContain(label);
      fireEvent.click(trigger);
      await waitFor(() =>
        expect(
          screen
            .getByRole('button', { name: 'October 2026' })
            .getAttribute('aria-pressed')
        ).toBe('true')
      );
      fireEvent.click(screen.getByRole('button', { name: 'March 2026' }));
      expect(state.navigateToDate).toHaveBeenCalledWith(new Date(2026, 2, 1));
    }
  );
  it.each(['workspace', 'preview'] as const)(
    'keeps date navigation and creation in the shared desktop %s header',
    (presentation) => {
      const goHome = vi.fn();
      render(() => (
        <Header
          presentation={presentation}
          leading={<button onClick={goHome}>Home</button>}
        />
      ));

      expect(
        screen.getByRole('heading', { name: 'October 2026' })
      ).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'Search events' })
      ).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'New event, call, or booking link' })
      ).toBeTruthy();
      expect(
        screen.queryByRole('button', { name: 'Booking links' })
      ).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Previous week' }));
      fireEvent.click(screen.getByRole('button', { name: 'Next week' }));
      fireEvent.click(screen.getByRole('button', { name: 'Go to today' }));
      fireEvent.click(screen.getByRole('button', { name: 'Home' }));
      expect(state.previous).toHaveBeenCalledOnce();
      expect(state.next).toHaveBeenCalledOnce();
      expect(state.today).toHaveBeenCalledOnce();
      expect(goHome).toHaveBeenCalledOnce();
      fireEvent.click(screen.getByRole('radio', { name: 'Agenda' }));
      expect(state.changeView).toHaveBeenCalledWith('agenda');
    }
  );

  it('keeps the loading header on one line at 320px and restores its full title when widened', () => {
    state.headerWidth = () => 320;
    const { container } = render(() => (
      <CalendarMainSkeleton date={new Date(2026, 9, 20)} period="timeGridWeek">
        <div>Loading calendar</div>
      </CalendarMainSkeleton>
    ));
    const row = screen.getByRole('heading').parentElement;
    if (!row) throw new Error('Missing loading header row');
    Object.defineProperty(row, 'scrollWidth', {
      get: () => headerContentWidth(row),
    });
    resizeHeader();
    expect(row.scrollWidth).toBeLessThanOrEqual(state.headerWidth() + 1);
    expect(screen.getByRole('heading', { name: 'Oct' })).toBeTruthy();
    expect(container.textContent).toContain('Loading calendar');

    state.headerWidth = () => 920;
    resizeHeader();
    expect(screen.getByRole('heading', { name: 'October 2026' })).toBeTruthy();
  });

  it.each([
    [920, 'October 2026', true, 'Today', 'New'],
    [760, 'October 2026', true, 'Today', 'New'],
    [724, 'October 2026', true, 'Today', 'New'],
    [722, 'October 2026', false, 'Today', 'New'],
    [550, 'October 2026', false, 'Today', 'New'],
    [502, 'October 2026', false, 'Today', ''],
    [450, 'Oct 2026', false, 'Today', ''],
    [394, 'Oct', false, 'Today', ''],
    [354, 'Oct', false, String(new Date().getDate()), ''],
  ] as const)(
    'collapses only the controls that do not fit at width %i',
    (width, heading, tabs, today, createLabel) => {
      state.headerWidth = () => width;
      render(() => <Header presentation="workspace" />);
      resizeHeader();
      expect(screen.getByRole('heading', { name: heading })).toBeTruthy();
      expect(Boolean(screen.queryByRole('radio', { name: 'Agenda' }))).toBe(
        tabs
      );
      expect(
        Boolean(screen.queryByRole('button', { name: 'Choose calendar view' }))
      ).toBe(!tabs);
      expect(
        screen.getByRole('button', { name: 'Go to today' }).textContent
      ).toBe(today);
      expect(
        screen.getByRole('button', { name: 'New event, call, or booking link' })
          .textContent
      ).toBe(createLabel);
    }
  );

  it.each(['workspace', 'preview'] as const)(
    'keeps normal controls and Today at the %s header own width, not its host width',
    (presentation) => {
      // The split context-menu wrapper uses display:contents and measures zero.
      state.width = () => 0;
      state.headerWidth = () => 920;
      render(() => <Header presentation={presentation} />);
      resizeHeader();
      expect(screen.getByRole('radio', { name: 'Agenda' })).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'Go to today' }).textContent
      ).toBe('Today');
      expect(
        screen.getByRole('heading', { name: 'October 2026' })
      ).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'New event, call, or booking link' })
          .textContent
      ).toBe('New');
      expect(
        screen
          .getByRole('button', { name: 'Search events' })
          .getAttribute('data-compact')
      ).toBe('false');
    }
  );
  it('restores normal controls when an embedded header grows without its host resizing', () => {
    state.width = () => 339;
    state.headerWidth = () => 354;
    render(() => <Header presentation="preview" />);
    resizeHeader();
    expect(
      screen.getByRole('button', { name: 'Go to today' }).textContent
    ).toBe(String(new Date().getDate()));
    expect(screen.queryByRole('radio', { name: 'Agenda' })).toBeNull();

    state.headerWidth = () => 920;
    resizeHeader();
    expect(
      screen.getByRole('button', { name: 'Go to today' }).textContent
    ).toBe('Today');
    expect(screen.getByRole('radio', { name: 'Agenda' })).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'New event, call, or booking link' })
        .textContent
    ).toBe('New');
  });

  it('places the sidebar toggle before calendar navigation when hidden', () => {
    state.sidebarHidden = true;
    render(() => <Header presentation="workspace" />);
    const topBar = screen
      .getByRole('heading')
      .closest('[data-view-shell-top-bar]');
    const buttons = topBar?.querySelectorAll('button');
    expect(buttons?.[0]?.textContent).toBe('Show navigation');
    expect(screen.getByRole('button', { name: 'Previous week' })).toBeTruthy();
  });

  it('keeps an active search expanded when the pane becomes compact', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const [width, setWidth] = createSignal(1200);
    state.headerWidth = width;
    render(() => <Header presentation="workspace" />);
    const search = screen.getByRole('button', { name: 'Search events' });
    resizeHeader();
    expect(search.getAttribute('data-expanded')).toBeNull();

    fireEvent.click(search);
    setWidth(640);
    resizeHeader();
    expect(search.getAttribute('data-expanded')).toBe('true');

    fireEvent.blur(search);
    expect(search.getAttribute('data-expanded')).toBe('false');
  });

  it('titles a week by the days it shows when its hidden Sunday is in the month before', () => {
    vi.stubGlobal('scrollTo', vi.fn());
    state.date = new Date(2025, 10, 30);
    state.showWeekends = false;
    render(() => <Header presentation="workspace" />);
    expect(screen.getByRole('heading', { name: 'December 2025' })).toBeTruthy();

    cleanup();
    state.touch = true;
    render(() => <Header presentation="workspace" />);
    expect(
      screen
        .getByRole('button', { name: 'Choose month' })
        .getAttribute('data-month')
    ).toBe(new Date(2025, 11, 1).toDateString());
  });

  it('lands a chosen month whose 1st is a hidden Saturday on a week that shows it', async () => {
    vi.stubGlobal('scrollTo', vi.fn());
    state.date = new Date(2026, 6, 1);
    state.showWeekends = false;
    render(() => <Header presentation="workspace" />);
    fireEvent.click(screen.getByRole('button', { name: 'Choose month' }));
    fireEvent.click(await screen.findByRole('button', { name: 'August 2026' }));
    expect(state.navigateToDate).toHaveBeenCalledWith(new Date(2026, 7, 3));
  });

  it('renders the touch month island with navigation and search', () => {
    state.touch = true;
    render(() => <Header presentation="workspace" />);
    expect(screen.getByRole('button', { name: 'Choose month' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Show sidebar' })).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'New event, call, or booking link' })
    ).toBeNull();
    expect(screen.queryByRole('heading', { name: 'October 2026' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Search events' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Search events' }));
    expect(state.navigate).toHaveBeenCalledWith({
      route: expect.objectContaining({ id: 'view-calendar-search' }),
    });
    fireEvent.click(screen.getByRole('button', { name: 'Go to today' }));
    expect(state.today).toHaveBeenCalledOnce();
    expect(
      screen.queryByRole('button', { name: 'Calendar settings' })
    ).toBeNull();
  });
});

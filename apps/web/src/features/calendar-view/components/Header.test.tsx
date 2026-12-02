import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Header } from './Header';

type SearchProps = {
  expanded?: boolean;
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
  navigate: vi.fn(() => Promise.resolve()),
  canTakeBookings: true,
  connectCalendar: vi.fn(() => Promise.resolve()),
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
vi.mock(
  '@components/app/split-layout/components/SplitHeaderContextMenu',
  () => ({
    SplitHeaderContextMenu: (props: { children: JSX.Element }) =>
      props.children,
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
vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({
    get width() {
      return state.width();
    },
    height: 60,
  }),
}));
vi.mock('@core/signal/create-label-collapse', () => ({
  createLabelCollapse: () => () => false,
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
vi.mock('@app/features/scheduling/queries/source', () => ({
  usePersonalBookingProfile: () => ({
    profile: { isSuccess: false, isPending: false },
    canTakeBookings: () => state.canTakeBookings,
  }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@app/features/calendar/hooks/use-connect-calendar', () => ({
  useConnectCalendar: () => state.connectCalendar,
}));
vi.mock('./CalendarSearch', () => ({
  CalendarSearch: (props: SearchProps) => (
    <button
      data-expanded={props.expanded}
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
vi.mock('./CalendarCreateMenu', () => ({
  CalendarCreateMenu: () => <button>New event or call</button>,
}));
vi.mock('@ui/components/Tour', () => ({ tourTarget: () => () => {} }));
vi.mock('../tour', () => ({
  CALENDAR_TOUR: {
    sidebarToggle: 'calendar-sidebar',
    period: 'calendar-period',
  },
}));

afterEach(() => {
  cleanup();
  state.touch = false;
  state.sidebarHidden = false;
  state.searchEnabled = true;
  state.canTakeBookings = true;
  state.width = () => 1200;
  state.date = new Date(2026, 9, 20);
  state.showWeekends = true;
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  document.documentElement.removeAttribute('data-touch-device');
});

describe('calendar headers', () => {
  it("connects a calendar from Booking links the way the person's own accounts need", async () => {
    state.canTakeBookings = false;
    render(() => <Header presentation="workspace" />);
    fireEvent.keyDown(screen.getByRole('button', { name: 'Booking links' }), {
      key: 'Enter',
    });
    const item = await screen.findByRole('menuitem', {
      name: 'Connect calendar',
    });
    fireEvent.keyDown(item, { key: 'Enter' });
    fireEvent.click(item);
    expect(state.connectCalendar).toHaveBeenCalledOnce();
  });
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
      document.documentElement.setAttribute('data-touch-device', 'false');
      render(() => <Header presentation="workspace" />);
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
        screen.getByRole('button', { name: 'New event or call' })
      ).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'Booking links' })
      ).toBeTruthy();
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

  it.each([
    [760, 'October 2026', true, false],
    [759, 'October 2026', false, true],
    [600, 'October 2026', false, true],
    [599, 'October 2026', false, true],
    [420, 'October 2026', false, true],
    [419, 'Oct 2026', false, true],
    [340, 'Oct 2026', false, true],
    [339, 'Oct', false, true],
  ] as const)(
    'collapses desktop controls at pane width %i',
    (width, heading, tabs, menu) => {
      state.width = () => width;
      render(() => <Header presentation="workspace" />);
      expect(screen.getByRole('heading', { name: heading })).toBeTruthy();
      expect(Boolean(screen.queryByRole('radio', { name: 'Agenda' }))).toBe(
        tabs
      );
      expect(
        Boolean(screen.queryByRole('button', { name: 'Choose calendar view' }))
      ).toBe(menu);
      const today = screen.getByRole('button', { name: 'Go to today' });
      expect(today.textContent).toBe(
        width < 600 ? String(new Date().getDate()) : 'Today'
      );
      expect(
        screen.getByRole('button', { name: 'Search events' })
      ).toBeTruthy();
      expect(
        screen.getByRole('button', { name: 'New event or call' })
      ).toBeTruthy();
      const booking = screen.getByRole('button', { name: 'Booking links' });
      expect(booking.parentElement?.dataset.compact).toBe(String(width < 600));
      expect(booking.dataset.size).toBe(width < 600 ? 'icon-md' : 'md');
      expect(
        booking.parentElement?.nextElementSibling?.contains(
          screen.queryByRole('button', { name: 'Choose calendar view' }) ??
            screen.getByRole('radio', { name: 'Agenda' })
        )
      ).toBe(true);
    }
  );

  it('uses the preview pane width to collapse its desktop header', () => {
    state.width = () => 339;
    render(() => <Header presentation="preview" />);
    expect(screen.getByRole('heading', { name: 'Oct' })).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'Choose calendar view' })
    ).toBeTruthy();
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
    state.width = width;
    render(() => <Header presentation="workspace" />);
    const search = screen.getByRole('button', { name: 'Search events' });
    expect(search.getAttribute('data-expanded')).toBeNull();

    fireEvent.click(search);
    setWidth(640);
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
      screen.queryByRole('button', { name: 'New event or call' })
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

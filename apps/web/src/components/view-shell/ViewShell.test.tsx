import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import {
  createListReturns,
  type ListReturns,
} from '@components/app/split-layout/list-return';
import { SplitPanel } from '@components/app/split-panel';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import {
  createSignal,
  type JSX,
  onMount,
  type ParentProps,
  Show,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CollectionPanes } from './CollectionPanes';
import {
  useViewShell,
  ViewNavigationControls,
  ViewShell,
  type ViewShellRootProps,
  ViewSidebarToggle,
} from './ViewShell';
import { ViewSidebar } from './ViewSidebar';

const measurement = vi.hoisted(() => ({
  touch: (): boolean => false,
  width: (): number | undefined => 1200,
}));

vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => measurement.touch(),
}));

vi.mock('@core/hotkey/hotkeys', () => ({ registerHotkey: vi.fn() }));

// The bars' split actions and hosted header overflow are outside these tests.
vi.mock(
  '@components/app/split-layout/components/SplitHeaderContextMenu',
  () => ({ SplitHeaderContextMenu: (props: ParentProps) => props.children })
);
vi.mock('../priority-collapse/PriorityCollapseOverflowSensor', () => ({
  createPriorityCollapseController: () => ({ setRow: () => {}, collapser: {} }),
  PriorityCollapseOverflowSensor: () => null,
}));

vi.mock('@solid-primitives/resize-observer', () => ({
  createResizeObserver: () => {},
  createElementSize: () => ({
    get width() {
      return measurement.width();
    },
    height: 800,
  }),
}));

vi.mock('./create-frame-width', () => ({
  createFrameWidth: () => () => measurement.width(),
}));

vi.mock('@ui', async () => ({
  ...(await import('../ui/utils/classname')),
  ...(await import('../ui/utils/press')),
  Layer: (props: ParentProps) => props.children,
  Button: (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
    <button
      aria-label={props['aria-label']}
      aria-expanded={props['aria-expanded']}
      onClick={props.onClick}
      onMouseDown={props.onMouseDown}
    >
      {props.children}
    </button>
  ),
}));

beforeEach(() => {
  const values = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
  });
  measurement.width = () => 1000;
  measurement.touch = () => false;
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it('keeps navigation controls inside their own workspaces', () => {
  const collapsed = new Map<string, () => boolean>();
  function Workspace(props: { id: string }) {
    function Controls() {
      collapsed.set(props.id, useViewShell().aside.isCollapsed);
      return (
        <>
          <ViewSidebarToggle action="expand" />
          <ViewSidebarToggle action="collapse" />
        </>
      );
    }
    return (
      <SplitPanelContext.Provider
        value={
          {
            handle: { isFirst: () => true },
            isPanelActive: () => true,
            splitHotkeyScope: props.id,
          } as unknown as SplitPanelContextType
        }
      >
        <ViewShell.Root asidePreferenceKey={props.id} data-testid={props.id}>
          <Controls />
        </ViewShell.Root>
      </SplitPanelContext.Provider>
    );
  }
  const view = render(() => (
    <>
      <Workspace id="home" />
      <Workspace id="mail" />
    </>
  ));
  const home = within(view.getByTestId('home'));
  const mail = within(view.getByTestId('mail'));
  fireEvent.click(home.getByRole('button', { name: 'Hide navigation' }));
  expect(collapsed.get('home')?.()).toBe(true);
  expect(collapsed.get('mail')?.()).toBe(false);
  fireEvent.click(mail.getByRole('button', { name: 'Hide navigation' }));
  expect(collapsed.get('mail')?.()).toBe(true);
  fireEvent.click(home.getByRole('button', { name: 'Show navigation' }));
  expect(collapsed.get('home')?.()).toBe(false);
  expect(collapsed.get('mail')?.()).toBe(true);
});

function setup(preserveDuringResize: boolean, app = 'tasks') {
  const [width, setWidth] = createSignal(1200);
  measurement.width = width;
  const view = render(() => (
    <ViewShell.Root
      resizable
      asidePreferenceKey={app}
      aside={{ preserveDuringResize }}
      main={{ preferredWidth: 640 }}
    >
      <ViewShell.Aside>
        <ViewSidebar.Header>
          <ViewSidebar.Title>Tasks</ViewSidebar.Title>
        </ViewSidebar.Header>
      </ViewShell.Aside>
      <ViewShell.Main>
        <ViewShell.TopBar />
      </ViewShell.Main>
    </ViewShell.Root>
  ));
  const asideWidth = () =>
    Number.parseFloat(
      view.container.querySelector('[data-view-shell-aside]')!.parentElement!
        .style.width
    );
  const growAside = async () => {
    fireEvent.keyDown(view.getByRole('separator'), { key: 'ArrowRight' });
    await Promise.resolve();
  };
  const dragAside = () => {
    fireEvent(
      view.getByRole('separator'),
      new MouseEvent('pointerdown', { bubbles: true, button: 0, clientX: 256 })
    );
    fireEvent(window, new MouseEvent('pointermove', { clientX: 296 }));
    fireEvent(window, new MouseEvent('pointerup', { clientX: 296 }));
  };
  const savedWidth = () =>
    localStorage.getItem(`macro:pref:view-sidebar:width:${app}`);
  return {
    ...view,
    asideWidth,
    growAside,
    dragAside,
    setWidth,
    savedWidth,
  };
}

describe('ViewShell aside resize preference', () => {
  it('widens touch navigation while keeping phone overlays and desktop widths unchanged', () => {
    const [touch, setTouch] = createSignal(true);
    measurement.touch = touch;
    const view = setup(false);
    expect(view.asideWidth()).toBeCloseTo(403);
    view.setWidth(1000);
    expect(view.asideWidth()).toBeCloseTo(403);
    view.setWidth(600);
    fireEvent.click(view.getByRole('button', { name: 'Show navigation' }));
    const overlay = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!;
    expect(Number.parseFloat(overlay.style.width)).toBeCloseTo(256);
    view.setWidth(1200);
    expect(view.asideWidth()).toBeCloseTo(403);
    setTouch(false);
    expect(view.asideWidth()).toBeCloseTo(256);
    expect(view.savedWidth()).toBeNull();
  });

  it('normalizes a wide touch resize so remounting does not compound its scale', async () => {
    const [touch, setTouch] = createSignal(true);
    measurement.touch = touch;
    const view = setup(false);
    await view.growAside();
    expect(view.asideWidth()).toBeCloseTo(423);
    expect(Number(view.savedWidth())).toBeCloseTo(423 / 1.57421875);
    view.unmount();
    setTouch(false);
    const restored = setup(false);
    expect(restored.asideWidth()).toBeCloseTo(423 / 1.57421875);
    setTouch(true);
    expect(restored.asideWidth()).toBeCloseTo(423);
    expect(Number(restored.savedWidth())).toBeCloseTo(423 / 1.57421875);
  });

  it('keeps a pointer resize from the sidebar minimum stable as the split grows', () => {
    const view = setup(false);
    view.setWidth(800);
    expect(view.asideWidth()).toBeCloseTo(224);
    view.dragAside();
    expect(view.asideWidth()).toBeCloseTo(264);
    for (const width of [801, 850, 900, 1200]) {
      view.setWidth(width);
      expect(view.asideWidth()).toBeCloseTo(264);
    }
  });

  it('keeps a manual resize in a constrained split stable as the split grows', async () => {
    const view = setup(false);
    view.setWidth(890);
    expect(view.asideWidth()).toBeCloseTo(249);
    await view.growAside();
    expect(view.asideWidth()).toBeCloseTo(269);
    for (const width of [891, 900, 1000, 1200]) {
      view.setWidth(width);
      expect(view.asideWidth()).toBeCloseTo(269);
    }
    view.setWidth(880);
    expect(view.asideWidth()).toBeCloseTo(259);
    view.setWidth(1200);
    expect(view.asideWidth()).toBeCloseTo(269);
  });

  it('preserves the chosen width through manual collapse and narrow overlays', async () => {
    const view = setup(false);
    await view.growAside();
    fireEvent.click(view.getByRole('button', { name: 'Hide navigation' }));
    view.setWidth(1100);
    fireEvent.click(view.getByRole('button', { name: 'Show navigation' }));
    expect(view.asideWidth()).toBeCloseTo(276);

    view.setWidth(600);
    fireEvent.click(view.getByRole('button', { name: 'Show navigation' }));
    expect(view.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
    const overlay = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!;
    expect(Number.parseFloat(overlay.style.width)).toBeCloseTo(276);
    fireEvent.click(
      view.getByRole('button', { name: 'Close navigation backdrop' })
    );
    view.setWidth(1200);
    expect(view.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
    expect(view.asideWidth()).toBeCloseTo(276);
    view.setWidth(1100);
    expect(view.asideWidth()).toBeCloseTo(276);
    expect(Number(view.savedWidth())).toBeCloseTo(276);
  });

  it('remembers the width after a pointer drag', () => {
    const view = setup(true);
    view.dragAside();
    expect(view.asideWidth()).toBeCloseTo(296);
    view.setWidth(1100);
    expect(view.asideWidth()).toBeCloseTo(296);
    expect(Number(view.savedWidth())).toBeCloseTo(296);
  });

  it.each([true, false])(
    'keeps the chosen width when the containing split resizes (preserve=%s)',
    async (preserve) => {
      const view = setup(preserve);
      expect(view.asideWidth()).toBeCloseTo(256);
      expect(view.savedWidth()).toBeNull();
      await view.growAside();
      expect(view.asideWidth()).toBeCloseTo(276);
      view.setWidth(1100);
      expect(view.asideWidth()).toBeCloseTo(276);
      view.setWidth(1400);
      expect(view.asideWidth()).toBeCloseTo(276);
      expect(Number(view.savedWidth())).toBeCloseTo(276);
    }
  );

  it('restores the dragged width per app after the view remounts', () => {
    const first = setup(false);
    first.dragAside();
    first.unmount();

    expect(setup(false).asideWidth()).toBeCloseTo(296);
    cleanup();
    expect(setup(false, 'email').asideWidth()).toBeCloseTo(256);
  });

  it('fits a saved width to the current bounds', () => {
    localStorage.setItem('macro:pref:view-sidebar:width:tasks', '900');
    const view = setup(false);
    expect(view.asideWidth()).toBeCloseTo(360);
  });

  it('yields to the main preference, then restores the chosen width', async () => {
    const view = setup(false);
    await view.growAside();
    view.setWidth(890);
    expect(view.asideWidth()).toBeCloseTo(249);
    view.setWidth(1200);
    expect(view.asideWidth()).toBeCloseTo(276);
    view.setWidth(700);
    view.setWidth(1200);
    expect(view.asideWidth()).toBeCloseTo(276);
  });
});

function Workspace(props: {
  app: string;
  asideRequired?: boolean;
  asidePinned?: boolean;
  asideList?: ViewShellRootProps['asideList'];
  breakpoints?: ViewShellRootProps['breakpoints'];
  mounted?: () => void;
}) {
  function Content() {
    const shell = useViewShell();
    onMount(() => props.mounted?.());
    return (
      <>
        <input aria-label={`${props.app} draft`} />
        <button type="button" onClick={shell.aside.collapse}>
          Collapse navigation
        </button>
      </>
    );
  }
  return (
    <section aria-label={props.app}>
      <ViewShell.Root
        asidePreferenceKey={props.app}
        asideRequired={props.asideRequired}
        asidePinned={props.asidePinned}
        asideList={props.asideList}
        breakpoints={props.breakpoints}
      >
        <ViewShell.Aside>
          <ViewSidebar.Header>
            <ViewSidebar.CloseButton />
            <ViewSidebar.Title>{props.app}</ViewSidebar.Title>
          </ViewSidebar.Header>
        </ViewShell.Aside>
        <ViewShell.Main>
          <ViewShell.TopBar>
            <h1>Selected item</h1>
          </ViewShell.TopBar>
          <Content />
        </ViewShell.Main>
      </ViewShell.Root>
    </section>
  );
}

it.each([720, 600, 400])(
  'keeps split close available in a %spx navigation overlay',
  (width) => {
    measurement.width = () => width;
    const [canClose, setCanClose] = createSignal(true);
    const panes = ['home', 'tasks', 'email'].map((app) => ({
      app,
      close: vi.fn(),
    }));
    render(() =>
      panes.map((pane) => (
        <SplitPanel.Root
          controller={{
            canClose,
            close: pane.close,
            canGoBack: () => false,
            goBack: vi.fn(),
            canGoForward: () => false,
            goForward: vi.fn(),
          }}
        >
          <Workspace app={pane.app} />
        </SplitPanel.Root>
      ))
    );

    for (const pane of panes) {
      const workspace = within(screen.getByRole('region', { name: pane.app }));
      fireEvent.click(
        workspace.getByRole('button', { name: 'Show navigation' })
      );
      expect(workspace.getByRole('button', { name: 'Close' })).toBeTruthy();
    }

    const email = within(screen.getByRole('region', { name: 'email' }));
    fireEvent.click(email.getByRole('button', { name: 'Close' }));
    expect(panes[2].close).toHaveBeenCalledOnce();
    expect(panes[0].close).not.toHaveBeenCalled();
    expect(panes[1].close).not.toHaveBeenCalled();

    setCanClose(false);
    expect(email.queryByRole('button', { name: 'Close' })).toBeNull();
    expect(email.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
  }
);

it('hides only the owning split and keeps the current item mounted', () => {
  const mounted = vi.fn();
  render(() => (
    <>
      <Workspace app="email" mounted={mounted} />
      <Workspace app="tasks" />
    </>
  ));
  const email = within(screen.getByRole('region', { name: 'email' }));
  const tasks = within(screen.getByRole('region', { name: 'tasks' }));
  fireEvent.input(email.getByRole('textbox'), {
    target: { value: 'Unsent draft' },
  });
  fireEvent.click(email.getByRole('button', { name: 'Hide navigation' }));
  expect(email.queryByRole('button', { name: 'Hide navigation' })).toBeNull();
  expect(tasks.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
  fireEvent.click(email.getByRole('button', { name: 'Show navigation' }));
  expect((email.getByRole('textbox') as HTMLInputElement).value).toBe(
    'Unsent draft'
  );
  expect(mounted).toHaveBeenCalledTimes(1);
});

it('restores visibility per app after remount and persists reopening', () => {
  const first = render(() => <Workspace app="email" />);
  fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
  first.unmount();
  const second = render(() => (
    <>
      <Workspace app="email" />
      <Workspace app="calendar" />
    </>
  ));
  expect(
    within(screen.getByRole('region', { name: 'calendar' })).getByRole(
      'button',
      { name: 'Hide navigation' }
    )
  ).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
  second.unmount();
  render(() => <Workspace app="email" />);
  expect(screen.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
});

function InSplit(props: {
  app: string;
  first: boolean;
  asideList?: ViewShellRootProps['asideList'];
}) {
  return (
    <SplitPanelContext.Provider
      value={
        {
          handle: { isFirst: () => props.first },
          isPanelActive: () => false,
          splitHotkeyScope: props.app,
        } as unknown as SplitPanelContextType
      }
    >
      <Workspace app={props.app} asideList={props.asideList} />
    </SplitPanelContext.Provider>
  );
}

it('opens secondary splits with navigation and leaves the preference alone', () => {
  const split = render(() => <InSplit app="email" first={false} />);
  expect(asideDocked()).toBe(true);
  fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
  expect(screen.getByRole('button', { name: 'Show navigation' })).toBeTruthy();
  split.unmount();
  const first = render(() => <InSplit app="email" first />);
  expect(screen.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
  first.unmount();
  render(() => <InSplit app="email" first={false} />);
  expect(screen.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
});

it('keeps a secondary split navigation choice when the split changes view', () => {
  const [app, setApp] = createSignal('home');
  render(() => (
    <SplitPanelContext.Provider
      value={
        {
          handle: { isFirst: () => false },
          isPanelActive: () => false,
          splitHotkeyScope: 'split',
          navigationCollapsed: createSignal(false),
        } as unknown as SplitPanelContextType
      }
    >
      <Show when={app()} keyed>
        {(current) => <Workspace app={current} />}
      </Show>
    </SplitPanelContext.Provider>
  ));
  fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
  setApp('agents');
  expect(screen.getByRole('region', { name: 'agents' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Show navigation' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
  setApp('home');
  expect(screen.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
});

it('reopens automatic narrow collapse as a dismissible overlay', () => {
  measurement.width = () => 600;
  render(() => <Workspace app="documents" />);
  fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
  expect(screen.getByRole('button', { name: 'Hide navigation' })).toBeTruthy();
  fireEvent.keyDown(screen.getByRole('button', { name: 'Hide navigation' }), {
    key: 'Escape',
  });
  expect(screen.getByRole('button', { name: 'Show navigation' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
  fireEvent.click(
    screen.getByRole('button', { name: 'Close navigation backdrop' })
  );
  expect(screen.getByRole('button', { name: 'Show navigation' })).toBeTruthy();
  expect(
    screen.queryByRole('button', { name: 'Close navigation backdrop' })
  ).toBeNull();
});

it('lets an open popup handle Escape before dismissing the navigation overlay', () => {
  measurement.width = () => 600;
  const [expanded, setExpanded] = createSignal(true);
  render(() => (
    <ViewShell.Root asidePreferenceKey="calendar">
      <ViewShell.Aside>
        <button type="button" aria-haspopup="menu" aria-expanded={expanded()}>
          Booking links
        </button>
        <button type="button" onKeyDown={(event) => event.preventDefault()}>
          Handled Escape
        </button>
        <Portal>
          <button type="button" role="menuitem">
            Manage booking links
          </button>
        </Portal>
      </ViewShell.Aside>
      <ViewShell.Main>
        <ViewShell.TopBar />
      </ViewShell.Main>
    </ViewShell.Root>
  ));
  fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
  const popupTrigger = screen.getByRole('button', { name: 'Booking links' });
  for (const target of [
    screen.getByRole('menuitem', { name: 'Manage booking links' }),
    popupTrigger,
    screen.getByRole('button', { name: 'Handled Escape' }),
  ]) {
    fireEvent.keyDown(target, { key: 'Escape' });
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
  }
  setExpanded(false);
  fireEvent.keyDown(popupTrigger, { key: 'Escape' });
  expect(
    screen.queryByRole('button', { name: 'Close navigation backdrop' })
  ).toBeNull();
});

const asideDocked = () =>
  !document
    .querySelector('[data-view-shell-aside]')!
    .parentElement!.classList.contains('hidden');

describe('pinned navigation', () => {
  it('docks wide navigation without a collapse control, even when saved hidden', () => {
    const unpinned = render(() => <Workspace app="settings" />);
    fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
    expect(asideDocked()).toBe(false);
    unpinned.unmount();

    render(() => <Workspace app="settings" asidePinned />);
    expect(asideDocked()).toBe(true);
    expect(
      screen.queryByRole('button', { name: 'Hide navigation' })
    ).toBeNull();
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();
  });

  it('collapses only into the narrow overlay, which starts closed', () => {
    const [width, setWidth] = createSignal(1000);
    measurement.width = width;
    render(() => <Workspace app="settings" asidePinned />);

    setWidth(600);
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();

    setWidth(1000);
    expect(asideDocked()).toBe(true);
    expect(
      screen.queryByRole('button', { name: 'Hide navigation' })
    ).toBeNull();
  });

  it('keeps an open narrow overlay open when the pin changes', () => {
    measurement.width = () => 600;
    const [pinned, setPinned] = createSignal(true);
    render(() => <Workspace app="channels" asidePinned={pinned()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));

    setPinned(false);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
    setPinned(true);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
  });
});

describe('required navigation', () => {
  it('docks a hidden wide sidebar without a collapse control until a selection returns', () => {
    const [required, setRequired] = createSignal(false);
    render(() => <Workspace app="channels" asideRequired={required()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
    expect(asideDocked()).toBe(false);
    const savePreference = vi.spyOn(localStorage, 'setItem');

    setRequired(true);
    expect(asideDocked()).toBe(true);
    expect(
      screen.queryByRole('button', { name: 'Hide navigation' })
    ).toBeNull();
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();

    setRequired(false);
    expect(asideDocked()).toBe(false);
    expect(
      screen.getByRole('button', { name: 'Show navigation' })
    ).toBeTruthy();
    expect(savePreference).not.toHaveBeenCalled();
  });

  it('animates the pin like a manual toggle', async () => {
    const originalAnimate = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'animate'
    );
    const animate = vi.fn<HTMLElement['animate']>(
      () => ({ cancel: vi.fn() }) as unknown as Animation
    );
    vi.stubGlobal(
      'matchMedia',
      vi.fn(() => ({ matches: false }))
    );
    Object.defineProperty(HTMLElement.prototype, 'animate', {
      configurable: true,
      value: animate,
    });
    try {
      const [required, setRequired] = createSignal(false);
      render(() => <Workspace app="channels" asideRequired={required()} />);
      fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
      await Promise.resolve();
      expect(animate).toHaveBeenCalled();
      const panelsAnimated = () =>
        new Set(animate.mock.contexts as HTMLElement[]);

      animate.mockClear();
      setRequired(true);
      await Promise.resolve();
      expect(
        panelsAnimated().has(
          document.querySelector('[data-view-shell-aside]')!.parentElement!
        )
      ).toBe(true);

      animate.mockClear();
      setRequired(false);
      await Promise.resolve();
      expect(animate).toHaveBeenCalled();
    } finally {
      if (originalAnimate) {
        Object.defineProperty(
          HTMLElement.prototype,
          'animate',
          originalAnimate
        );
      } else {
        Reflect.deleteProperty(HTMLElement.prototype, 'animate');
      }
    }
  });

  it('ignores a programmatic collapse while pinned', () => {
    const [required, setRequired] = createSignal(true);
    function Pinned() {
      const shell = useViewShell();
      return (
        <button type="button" onClick={shell.aside.collapse}>
          Collapse programmatically
        </button>
      );
    }
    render(() => (
      <ViewShell.Root asidePreferenceKey="channels" asideRequired={required()}>
        <ViewShell.Aside>
          <ViewSidebar.Header>
            <ViewSidebar.Title>channels</ViewSidebar.Title>
          </ViewSidebar.Header>
          <Pinned />
        </ViewShell.Aside>
        <ViewShell.Main>
          <ViewShell.TopBar />
        </ViewShell.Main>
      </ViewShell.Root>
    ));
    fireEvent.click(
      screen.getByRole('button', { name: 'Collapse programmatically' })
    );
    expect(asideDocked()).toBe(true);

    setRequired(false);
    expect(asideDocked()).toBe(true);
    expect(
      screen.getByRole('button', { name: 'Hide navigation' })
    ).toBeTruthy();
  });

  it('opens the narrow overlay and closes it again once something is selected', () => {
    const [width, setWidth] = createSignal(1000);
    const [required, setRequired] = createSignal(true);
    measurement.width = width;
    render(() => <Workspace app="channels" asideRequired={required()} />);

    setWidth(600);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
    fireEvent.click(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    );
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Show navigation' })
    ).toBeTruthy();

    setRequired(false);
    setRequired(true);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
    setRequired(false);
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();

    setWidth(1000);
    expect(
      screen.getByRole('button', { name: 'Hide navigation' })
    ).toBeTruthy();
  });
});

describe.each(['home', 'channels', 'tasks', 'email'])(
  '%s responsive sidebar',
  (app) => {
    it('restores automatic collapse but preserves an explicit desktop collapse', () => {
      const [width, setWidth] = createSignal(1000);
      measurement.width = width;
      render(() => <Workspace app={app} />);

      setWidth(600);
      expect(
        screen.getByRole('button', { name: 'Show navigation' })
      ).toBeTruthy();
      setWidth(1000);
      expect(
        screen.getByRole('button', { name: 'Hide navigation' })
      ).toBeTruthy();

      fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
      setWidth(600);
      setWidth(1000);
      expect(
        screen.getByRole('button', { name: 'Show navigation' })
      ).toBeTruthy();
    });

    it.each(['open', 'escape', 'backdrop', 'toggle'] as const)(
      'restores navigation after using a narrow overlay (%s)',
      (dismissal) => {
        const [width, setWidth] = createSignal(1000);
        measurement.width = width;
        const view = render(() => <Workspace app={app} />);

        setWidth(600);
        fireEvent.click(
          screen.getByRole('button', { name: 'Show navigation' })
        );
        if (dismissal === 'escape') {
          fireEvent.keyDown(
            screen.getByRole('button', { name: 'Hide navigation' }),
            {
              key: 'Escape',
            }
          );
        } else if (dismissal !== 'open') {
          fireEvent.click(
            screen.getByRole('button', {
              name:
                dismissal === 'backdrop'
                  ? 'Close navigation backdrop'
                  : 'Hide navigation',
            })
          );
        }
        if (dismissal !== 'open') {
          expect(
            screen.getByRole('button', { name: 'Show navigation' })
          ).toBeTruthy();
        }

        setWidth(1000);
        expect(
          screen.getByRole('button', { name: 'Hide navigation' })
        ).toBeTruthy();
        expect(
          screen.queryByRole('button', { name: 'Close navigation backdrop' })
        ).toBeNull();
        setWidth(600);
        expect(
          screen.queryByRole('button', { name: 'Hide navigation' })
        ).toBeNull();
        setWidth(1000);
        view.unmount();
        render(() => <Workspace app={app} />);
        expect(
          screen.getByRole('button', { name: 'Hide navigation' })
        ).toBeTruthy();
      }
    );

    it.each([false, true])(
      'preserves a hidden wide sidebar after using a narrow overlay (dismiss=%s)',
      (dismiss) => {
        const [width, setWidth] = createSignal(1000);
        measurement.width = width;
        const view = render(() => <Workspace app={app} />);
        fireEvent.click(
          screen.getByRole('button', { name: 'Hide navigation' })
        );
        const savePreference = vi.spyOn(localStorage, 'setItem');

        setWidth(600);
        fireEvent.click(
          screen.getByRole('button', { name: 'Show navigation' })
        );
        expect(
          screen.getByRole('button', { name: 'Hide navigation' })
        ).toBeTruthy();
        if (dismiss) {
          fireEvent.click(
            screen.getByRole('button', { name: 'Hide navigation' })
          );
        }
        expect(savePreference).not.toHaveBeenCalled();

        setWidth(1000);
        expect(
          screen.queryByRole('button', { name: 'Hide navigation' })
        ).toBeNull();
        expect(
          screen.getByRole('button', { name: 'Show navigation' })
        ).toBeTruthy();
        view.unmount();
        render(() => <Workspace app={app} />);
        expect(
          screen.getByRole('button', { name: 'Show navigation' })
        ).toBeTruthy();
      }
    );
  }
);

describe('automatic docked navigation exit', () => {
  const originalAnimate = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    'animate'
  );
  const animations: { target: HTMLElement; animation: Animation }[] = [];
  const animate = vi.fn<HTMLElement['animate']>(function (this: HTMLElement) {
    const animation = {
      cancel: vi.fn(),
      onfinish: null,
    } as unknown as Animation;
    animations.push({ target: this, animation });
    return animation;
  });
  beforeEach(() => {
    animations.length = 0;
    animate.mockClear();
    vi.stubGlobal(
      'matchMedia',
      vi.fn(() => ({ matches: false }))
    );
    Object.defineProperty(HTMLElement.prototype, 'animate', {
      configurable: true,
      value: animate,
    });
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
      function (this: HTMLElement) {
        return new DOMRect(
          0,
          0,
          this.matches('[data-resize-panel]') &&
            !this.classList.contains('hidden')
            ? Number.parseFloat(this.style.width)
            : 0,
          800
        );
      }
    );
  });
  afterEach(() => {
    vi.restoreAllMocks();
    if (originalAnimate) {
      Object.defineProperty(HTMLElement.prototype, 'animate', originalAnimate);
    } else {
      Reflect.deleteProperty(HTMLElement.prototype, 'animate');
    }
  });

  it.each([
    [undefined, 600],
    [undefined, 1000],
    [0, 600],
    [0, 1000],
  ] as const)(
    'settles an initial width of %s at %s without animating the Home content',
    async (initialWidth, settledWidth) => {
      const [width, setWidth] = createSignal<number | undefined>(initialWidth);
      measurement.width = width;
      const view = render(() => <Workspace app="home" />);
      const savePreference = vi.spyOn(localStorage, 'setItem');

      setWidth(settledWidth);
      await Promise.resolve();

      expect(animate).not.toHaveBeenCalled();
      expect(
        view.container.querySelectorAll('[data-view-shell-aside]')
      ).toHaveLength(settledWidth === 600 ? 0 : 1);
      expect(savePreference).not.toHaveBeenCalled();

      setWidth(settledWidth === 600 ? 1000 : 600);
      await Promise.resolve();
      expect(animate).toHaveBeenCalled();
    }
  );

  it('retains and collapses the docked host until its 140ms exit finishes', async () => {
    const [width, setWidth] = createSignal(1000);
    measurement.width = width;
    const view = render(() => <Workspace app="tasks" />);
    const docked = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!.parentElement!;
    const savePreference = vi.spyOn(localStorage, 'setItem');

    setWidth(600);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(1);
    expect(docked.isConnected).toBe(true);
    expect(docked.classList.contains('hidden')).toBe(true);
    const main = view.container.querySelector<HTMLElement>(
      '[data-view-shell-main]'
    )!.parentElement!;
    expect(main.style.left).toBe('0px');
    expect(main.style.width).toBe('600px');
    expect(
      screen.getByRole('button', { name: 'Show navigation' })
    ).toBeTruthy();
    await Promise.resolve();
    const exitIndex = animations.findIndex(({ target }) => target === docked);
    const exit = animations[exitIndex]?.animation;
    expect(exit).toBeDefined();
    expect(animate.mock.calls[exitIndex]?.[0]).toMatchObject([
      { width: '256px' },
      { width: '0px', opacity: 0 },
    ]);
    expect(animate.mock.calls[exitIndex]?.[1]).toMatchObject({ duration: 140 });
    expect(docked.style.display).toBe('block');
    expect(savePreference).not.toHaveBeenCalled();
    fireEvent.click(
      screen.getByRole('button', { name: 'Collapse navigation' })
    );

    exit?.onfinish?.(new Event('finish') as AnimationPlaybackEvent);
    expect(docked.isConnected).toBe(false);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(0);
    expect(savePreference).not.toHaveBeenCalled();
  });

  it.each([undefined, 0, 600])(
    'ignores stale exits after width %s during a wide reversal',
    async (intermediateWidth) => {
      const [width, setWidth] = createSignal<number | undefined>(1000);
      measurement.width = width;
      const view = render(() => <Workspace app="tasks" />);
      const docked = view.container.querySelector<HTMLElement>(
        '[data-view-shell-aside]'
      )!.parentElement!;
      setWidth(600);
      await Promise.resolve();
      const stale = animations.find(
        ({ target }) => target === docked
      )?.animation;
      setWidth(intermediateWidth);
      setWidth(1000);
      stale?.onfinish?.(new Event('finish') as AnimationPlaybackEvent);
      await Promise.resolve();
      expect(docked.isConnected).toBe(true);
      expect(docked.classList.contains('hidden')).toBe(false);
      expect(
        view.container.querySelectorAll('[data-view-shell-aside]')
      ).toHaveLength(1);
      expect(
        screen.getByRole('button', { name: 'Hide navigation' })
      ).toBeTruthy();
    }
  );

  it('cancels an exit before its animation starts when the breakpoint reverses', async () => {
    const [width, setWidth] = createSignal(1000);
    measurement.width = width;
    const view = render(() => <Workspace app="tasks" />);
    const docked = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!.parentElement!;
    setWidth(600);
    setWidth(1000);
    await Promise.resolve();
    expect(docked.isConnected).toBe(true);
    expect(docked.classList.contains('hidden')).toBe(false);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(1);
  });

  it('keeps the overlay mounted when breakpoint settings change within narrow', () => {
    measurement.width = () => 600;
    const [breakpoints, setBreakpoints] = createSignal({ narrow: 720 });
    const view = render(() => (
      <Workspace app="tasks" breakpoints={breakpoints()} />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    const overlay = view.container.querySelector('[data-view-shell-aside]');
    setBreakpoints({ narrow: 700 });
    expect(view.container.querySelector('[data-view-shell-aside]')).toBe(
      overlay
    );
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
  });

  it('gives explicit opening and required navigation priority over an unfinished exit', async () => {
    const [width, setWidth] = createSignal(1000);
    const [required, setRequired] = createSignal(false);
    measurement.width = width;
    const view = render(() => (
      <Workspace app="tasks" asideRequired={required()} />
    ));
    const docked = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!.parentElement!;
    setWidth(600);
    await Promise.resolve();
    const stale = animations.find(({ target }) => target === docked)?.animation;
    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    expect(docked.isConnected).toBe(false);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(1);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
    stale?.onfinish?.(new Event('finish') as AnimationPlaybackEvent);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(1);
    fireEvent.click(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    );
    setWidth(1000);
    setWidth(600);
    setRequired(true);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(1);
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();
  });

  it('keeps the pending exit through a pin change at the narrow breakpoint', async () => {
    const [width, setWidth] = createSignal(1000);
    const [pinned, setPinned] = createSignal(true);
    measurement.width = width;
    const view = render(() => <Workspace app="tasks" asidePinned={pinned()} />);
    const docked = view.container.querySelector<HTMLElement>(
      '[data-view-shell-aside]'
    )!.parentElement!;
    setWidth(600);
    await Promise.resolve();
    const exit = animations.find(({ target }) => target === docked)?.animation;
    expect(exit).toBeDefined();
    setPinned(false);
    expect(docked.isConnected).toBe(true);
    expect(exit?.onfinish).toBeTruthy();
    exit?.onfinish?.(new Event('finish') as AnimationPlaybackEvent);
    expect(docked.isConnected).toBe(false);
    expect(
      view.container.querySelectorAll('[data-view-shell-aside]')
    ).toHaveLength(0);
  });

  it.each(['reduced motion', 'missing WAAPI'])(
    'releases the docked host without animation for %s',
    async (fallback) => {
      if (fallback === 'reduced motion') {
        vi.stubGlobal(
          'matchMedia',
          vi.fn(() => ({ matches: true }))
        );
      } else {
        Reflect.deleteProperty(HTMLElement.prototype, 'animate');
      }
      const [width, setWidth] = createSignal(1000);
      measurement.width = width;
      const view = render(() => <Workspace app="tasks" />);
      const docked = view.container.querySelector<HTMLElement>(
        '[data-view-shell-aside]'
      )!.parentElement!;
      setWidth(600);
      await Promise.resolve();
      expect(docked.isConnected).toBe(false);
      expect(
        view.container.querySelectorAll('[data-view-shell-aside]')
      ).toHaveLength(0);
      expect(animate).not.toHaveBeenCalled();
    }
  );
});

describe('list navigation', () => {
  const main = () => document.querySelector('[data-view-shell-main]')!;
  const list = () => document.querySelector('[data-view-shell-aside]')!;

  it('fills a narrow shell with the list until an item opens, then goes back to it', () => {
    const [width, setWidth] = createSignal(600);
    measurement.width = width;
    const [open, setOpen] = createSignal(false);
    const onBack = vi.fn(() => setOpen(false));
    render(() => (
      <Workspace app="channels" asideList={{ open: open(), onBack }} />
    ));

    expect(screen.getByText('channels')).toBeTruthy();
    expect(main().getAttribute('aria-hidden')).toBe('true');
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    expect(
      screen.queryByRole('button', { name: 'Hide navigation' })
    ).toBeNull();

    const listElement = list();
    setOpen(true);
    // Hidden, not unmounted, so the list keeps its scroll position.
    expect(list()).toBe(listElement);
    expect(list().getAttribute('aria-hidden')).toBe('true');
    expect(main().getAttribute('aria-hidden')).not.toBe('true');
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(onBack).toHaveBeenCalledOnce();
    expect(list().getAttribute('aria-hidden')).not.toBe('true');
    expect(document.activeElement).toBe(listElement);

    // Focus handed to the pane around the view also returns to the list.
    const pane = screen.getByRole('region', { name: 'channels' });
    pane.tabIndex = -1;
    setOpen(true);
    pane.focus();
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(document.activeElement).toBe(listElement);

    setOpen(true);
    setWidth(1000);
    expect(asideDocked()).toBe(true);
    expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
    expect(
      screen.getByRole('button', { name: 'Show navigation' })
    ).toBeTruthy();
  });

  it('tells the list when it fills the shell', () => {
    const [width, setWidth] = createSignal(600);
    measurement.width = width;
    const [open, setOpen] = createSignal(false);
    let shell: ReturnType<typeof useViewShell> | undefined;
    function Probe() {
      shell = useViewShell();
      return null;
    }
    render(() => (
      <ViewShell.Root
        asidePreferenceKey="fills"
        asideList={{ open: open(), onBack: vi.fn() }}
      >
        <Probe />
      </ViewShell.Root>
    ));
    expect(shell?.aside.fillsShell()).toBe(true);
    setOpen(true);
    expect(shell?.aside.fillsShell()).toBe(false);
    setOpen(false);
    setWidth(1000);
    expect(shell?.aside.fillsShell()).toBe(false);
  });

  function ListSplit(props: {
    asideList: ViewShellRootProps['asideList'];
    children: JSX.Element;
    listReturns?: ListReturns;
  }) {
    return (
      <SplitLayoutContext.Provider
        value={
          {
            manager: { listReturns: props.listReturns },
          } as unknown as { manager: SplitManager }
        }
      >
        <SplitPanelContext.Provider
          value={
            {
              handle: { id: 'split', isFirst: () => true },
              isPanelActive: () => true,
              splitHotkeyScope: 'split',
              layoutRefs: {},
            } as unknown as SplitPanelContextType
          }
        >
          <ViewShell.Root
            asidePreferenceKey="notifications"
            asideList={props.asideList}
          >
            <ViewShell.Aside>
              <h2>List</h2>
              <ViewSidebarToggle action="collapse" />
            </ViewShell.Aside>
            <ViewShell.Main>{props.children}</ViewShell.Main>
          </ViewShell.Root>
        </SplitPanelContext.Provider>
      </SplitLayoutContext.Provider>
    );
  }

  it('gives a hosted preview top bar Back when narrow and Show navigation when wide', () => {
    const [width, setWidth] = createSignal(600);
    measurement.width = width;
    const onBack = vi.fn();
    render(() => (
      <ListSplit asideList={{ open: true, onBack }}>
        <SplitHeaderScope.Root>
          <SplitHeaderScope.TopBar />
        </SplitHeaderScope.Root>
      </ListSplit>
    ));

    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(onBack).toHaveBeenCalledOnce();

    setWidth(1000);
    expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Hide navigation' }));
    expect(
      screen.getByRole('button', { name: 'Show navigation' })
    ).toBeTruthy();
  });

  it('leaves a hosted top bar outside a list aside to its content', () => {
    measurement.width = () => 1000;
    render(() => (
      <ViewShell.Root asidePreferenceKey="home" aside={false}>
        <ViewShell.Main>
          <SplitPanelContext.Provider
            value={
              {
                handle: { isFirst: () => true },
                layoutRefs: {},
              } as unknown as SplitPanelContextType
            }
          >
            <SplitHeaderScope.Root>
              <SplitHeaderScope.TopBar />
            </SplitHeaderScope.Root>
          </SplitPanelContext.Provider>
        </ViewShell.Main>
      </ViewShell.Root>
    ));

    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();
  });

  it('offers a view nested in Main Back to the list in place of its navigation', () => {
    measurement.width = () => 600;
    const onBack = vi.fn();
    render(() => (
      <ListSplit asideList={{ open: true, onBack }}>
        <ViewShell.Root asidePreferenceKey="calendar">
          <ViewShell.Aside>
            <h2>Calendars</h2>
          </ViewShell.Aside>
          <ViewShell.Main>
            <ViewShell.TopBar navigation={false}>
              <ViewNavigationControls />
            </ViewShell.TopBar>
          </ViewShell.Main>
        </ViewShell.Root>
      </ListSplit>
    ));

    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("lets the rail's second press take a narrow item back to its list", () => {
    const [width, setWidth] = createSignal(600);
    measurement.width = width;
    const [open, setOpen] = createSignal(true);
    const onBack = vi.fn(() => setOpen(false));
    const listReturns = createListReturns();
    render(() => (
      <ListSplit asideList={{ open: open(), onBack }} listReturns={listReturns}>
        <p>Item</p>
      </ListSplit>
    ));

    expect(listReturns.returnToList('split')).toBe(true);
    expect(onBack).toHaveBeenCalledOnce();
    // At the list there is nothing to leave.
    expect(listReturns.returnToList('split')).toBe(false);

    // Wide, the list is beside the item already: the press keeps the item.
    setOpen(true);
    setWidth(1000);
    expect(listReturns.returnToList('split')).toBe(false);
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("lets the rail's second press take a collection detail back to its list", () => {
    const [touch, setTouch] = createSignal(false);
    measurement.touch = touch;
    measurement.width = () => 1000;
    const [hasDetail, setHasDetail] = createSignal(true);
    const returnToList = vi.fn(() => {
      setHasDetail(false);
    });
    const listReturns = createListReturns();
    render(() => (
      <SplitLayoutContext.Provider
        value={{ manager: { listReturns } as unknown as SplitManager }}
      >
        <SplitPanelContext.Provider
          value={
            {
              handle: { id: 'split', isFirst: () => true },
              isPanelActive: () => true,
              splitHotkeyScope: 'split',
              layoutRefs: {},
            } as unknown as SplitPanelContextType
          }
        >
          <ViewShell.Root asidePreferenceKey="tasks" contentLayout="collection">
            <CollectionPanes
              list={<p>Tasks</p>}
              hasDetail={hasDetail()}
              returnToList={returnToList}
            >
              <p>Task</p>
            </CollectionPanes>
          </ViewShell.Root>
        </SplitPanelContext.Provider>
      </SplitLayoutContext.Provider>
    ));

    // Desktop, the detail takes the list's place.
    expect(listReturns.returnToList('split')).toBe(true);
    expect(returnToList).toHaveBeenCalledOnce();
    expect(listReturns.returnToList('split')).toBe(false);

    // Wide touch keeps the list beside the detail: the press keeps it open.
    setHasDetail(true);
    setTouch(true);
    expect(listReturns.returnToList('split')).toBe(false);
    expect(returnToList).toHaveBeenCalledOnce();
  });

  it('shows a new split its list on either side of the breakpoint', () => {
    const [width, setWidth] = createSignal(1000);
    measurement.width = width;
    render(() => (
      <InSplit
        app="notifications"
        first={false}
        asideList={{ open: false, onBack: vi.fn() }}
      />
    ));

    // Wide, the list docks beside the empty preview, as in any split.
    expect(asideDocked()).toBe(true);
    expect(main().getAttribute('aria-hidden')).not.toBe('true');
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();

    // Narrow, it fills the split instead of hiding behind a toggle.
    setWidth(600);
    expect(list().getAttribute('aria-hidden')).not.toBe('true');
    expect(main().getAttribute('aria-hidden')).toBe('true');
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();

    setWidth(1000);
    expect(asideDocked()).toBe(true);
    expect(main().getAttribute('aria-hidden')).not.toBe('true');
  });
});

it('keeps collection sheet visibility independent of the saved desktop sidebar preference', () => {
  const [touch, setTouch] = createSignal(true);
  measurement.touch = touch;
  let shell: ReturnType<typeof useViewShell> | undefined;
  function Probe() {
    shell = useViewShell();
    return null;
  }
  render(() => (
    <ViewShell.Root
      contentLayout="collection"
      asidePreferenceKey="collection-preference"
    >
      <Probe />
    </ViewShell.Root>
  ));
  expect(shell?.aside.isSheet()).toBe(true);
  expect(shell?.aside.isCollapsed()).toBe(true);
  shell?.aside.expand();
  expect(shell?.aside.isOverlay()).toBe(true);
  setTouch(false);
  expect(shell?.aside.isCollapsed()).toBe(false);
  shell?.aside.collapse();
  expect(shell?.aside.isCollapsed()).toBe(true);
  setTouch(true);
  expect(shell?.aside.isOverlay()).toBe(false);
  shell?.aside.expand();
  expect(shell?.aside.isOverlay()).toBe(true);
  setTouch(false);
  expect(shell?.aside.isCollapsed()).toBe(true);
});

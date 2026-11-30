import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { createMutable } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';
import { ViewShellReturnToListContext } from '../../view-shell/view-shell-context';
import { SplitHeaderScope, useSplitHeaderScope } from '../SplitHeaderScope';
import { SplitHeaderLeft } from '../split-layout/components/SplitHeader';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '../split-layout/context';
import { MobileHeader } from './mobile-header';

vi.mock('../side-panel', () => ({
  SidePanel: { Toggle: () => <button>Show details</button> },
  useSidePanel: () => ({ hasSections: () => true, isOpen: () => false }),
}));
vi.mock('@core/component/EntityIcon', () => ({ EntityIcon: () => null }));
vi.mock('../../priority-collapse/PriorityCollapseOverflowSensor', () => ({
  createPriorityCollapseController: () => ({
    setRow: () => {},
    collapser: {},
  }),
  PriorityCollapseOverflowSensor: () => null,
}));

afterEach(cleanup);

/** The hosting pane's bar: the slots a `SplitHeaderScope.TopBar` registers. */
function HostedBar() {
  const scope = useSplitHeaderScope();
  return (
    <header aria-label="Hosted header">
      <div ref={(element) => scope?.setLayoutRef('headerLeft', element)} />
      <div ref={(element) => scope?.setLayoutRef('headerRight', element)} />
    </header>
  );
}

it('lands in the bar of the pane that hosts it and leaves the split’s header alone', () => {
  const [displayName, setDisplayName] = createSignal('Tasks');
  const layoutRefs = createMutable<SplitPanelContextType['layoutRefs']>({});
  const panel = {
    handle: { displayName, setDisplayName },
    layoutRefs,
    mobileHeaderOwner: createSignal<symbol>(),
    titleFileMenuTrigger: () => undefined,
  } as unknown as SplitPanelContextType;
  const [mobileView, setMobileView] = createSignal(false);

  render(() => (
    <SplitPanelContext.Provider value={panel}>
      <header aria-label="Split header">
        <div ref={(element) => (layoutRefs.headerLeft = element)} />
      </header>
      <SplitHeaderLeft>
        <span>Tasks list</span>
      </SplitHeaderLeft>
      <SplitHeaderScope.Root>
        <HostedBar />
        <SplitHeaderLeft>
          <span>Breadcrumbs</span>
        </SplitHeaderLeft>
        <Show when={mobileView()}>
          <MobileHeader trailing={<MobileHeader.Info />}>
            <MobileHeader.Title label="Quarterly plan" />
          </MobileHeader>
        </Show>
      </SplitHeaderScope.Root>
    </SplitPanelContext.Provider>
  ));

  const hosted = screen.getByRole('banner', { name: 'Hosted header' });
  const split = screen.getByRole('banner', { name: 'Split header' });
  expect(hosted.textContent).toBe('Breadcrumbs');

  setMobileView(true);
  expect(hosted.textContent).toBe('Quarterly planShow details');
  expect(
    within(hosted).getByRole('button', { name: 'Show details' })
  ).toBeTruthy();
  expect(split.textContent).toBe('Tasks list');

  setMobileView(false);
  expect(hosted.textContent).toBe('Breadcrumbs');
});

it('returns to the owning list without a supplied Back handler or split history', () => {
  const back = vi.fn();
  const goBack = vi.fn();
  const panel = {
    handle: {
      content: () => ({ type: 'component', id: 'reviews' }),
      canGoBack: () => false,
      goBack,
    },
  } as unknown as SplitPanelContextType;
  render(() => (
    <SplitPanelContext.Provider value={panel}>
      <ViewShellReturnToListContext.Provider value={() => back}>
        <MobileHeader.Back />
      </ViewShellReturnToListContext.Provider>
    </SplitPanelContext.Provider>
  ));
  const button = screen.getByRole('button');
  expect(button.hasAttribute('disabled')).toBe(false);
  fireEvent.click(button);
  expect(back).toHaveBeenCalledOnce();
  expect(goBack).not.toHaveBeenCalled();
});

it('retains split history when no list owns Back', () => {
  const goBack = vi.fn();
  const panel = {
    handle: {
      content: () => ({ type: 'component', id: 'reviews' }),
      canGoBack: () => true,
      goBack,
    },
  } as unknown as SplitPanelContextType;
  render(() => (
    <SplitPanelContext.Provider value={panel}>
      <MobileHeader.Back />
    </SplitPanelContext.Provider>
  ));
  fireEvent.click(screen.getByRole('button'));
  expect(goBack).toHaveBeenCalledOnce();
});

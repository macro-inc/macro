import '@app/index.css';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import { setGlobalTabManager } from '@app/signal/tabLayout';
import { DesktopTitleBar } from '@components/app/DesktopTitleBar';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import type {
  DesktopTab,
  TabManager,
} from '@components/app/tab-layout/tab-manager';
import { render } from 'solid-js/web';

// Stand-ins for the managers the macOS title bar reads: two tabs and one
// split that can go back.
const TABS = [{ id: 'home' }, { id: 'inbox' }] as unknown as DesktopTab[];
const TITLES: Record<string, string> = { home: 'Home', inbox: 'Inbox' };

setGlobalTabManager({
  tabs: () => TABS,
  activeTabId: () => 'home',
  tabTitle: (tab: DesktopTab) => TITLES[tab.id],
  tabPaneCount: () => 1,
  activateTab: () => {},
  closeTab: () => {},
  newTab: () => {},
} as unknown as TabManager);

setGlobalSplitManager({
  activeSplit: () => ({
    canGoBack: () => true,
    canGoForward: () => false,
  }),
  activeSplitId: () => undefined,
  canAppendSplit: () => true,
} as unknown as SplitManager);

/**
 * Where macOS draws the window buttons (12px circles from x = 16, centered
 * 22px down), and a guide line through their centers, so the fixture shows
 * what the controls line up with. Decorative only.
 */
function TrafficLights() {
  return (
    <div aria-hidden="true" class="pointer-events-none">
      {['#ff5f57', '#febc2e', '#28c840'].map((color, index) => (
        <div
          class="absolute top-4 size-3 rounded-full"
          style={{ left: `${16 + index * 20}px`, background: color }}
        />
      ))}
      <div class="absolute inset-x-0 top-[22px] h-px bg-accent/60" />
    </div>
  );
}

// The app frame as `Layout` draws it on macOS: the title bar over 40px of
// clearance, then the content card inset 6px (SplitLayout's bento gutter).
render(
  () => (
    <div class="relative h-screen w-full bg-page pt-[40px] text-ink">
      <DesktopTitleBar />
      <TrafficLights />
      <div class="m-1.5 h-40 rounded-lg border border-edge bg-panel" />
    </div>
  ),
  document.getElementById('root')!
);

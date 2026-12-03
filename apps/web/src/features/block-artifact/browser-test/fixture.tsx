/**
 * The desktop Artifacts page over artifacts held in memory: the real view,
 * sidebar and cards, with pictures drawn by `preview-stub.ts`. `?theme=light`
 * shows it light, `?state=loading|empty` the page's other states.
 */

import '@fontsource-variable/inter';
import '../../../index.css';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import {
  type ArtifactItem,
  type ArtifactsPageModel,
  type ArtifactsTab,
  inTab,
  searchArtifacts,
} from '../core/gallery';
import { ArtifactGalleryView } from '../views/artifact-gallery';

const PARAMS = new URLSearchParams(location.search);
const IS_LIGHT = PARAMS.get('theme') === 'light';
const STATE = PARAMS.get('state');
document.documentElement.dataset.themeLight = String(IS_LIGHT);
for (const [token, value] of Object.entries(
  (IS_LIGHT ? macroLightTheme : macroDarkTheme).colorTokens
)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

const DAY = 86_400_000;
const at = (daysAgo: number) =>
  new Date(Date.now() - daysAgo * DAY).toISOString();
const item = (
  id: number,
  name: string,
  owner: string | undefined,
  daysAgo: number,
  gallery?: ArtifactItem['gallery']
): ArtifactItem => ({
  documentId: `0190f5a0-0000-7000-8000-${String(id).padStart(12, '0')}`,
  name,
  ownerId: owner ?? 'me',
  ownerName: owner ?? 'You',
  updatedAt: at(daysAgo),
  mine: owner === undefined,
  gallery,
});

const ITEMS: ArtifactItem[] =
  STATE === 'empty'
    ? []
    : [
        item(1, 'Pipeline dashboard', undefined, 0, {
          currentVersion: 4,
          remixCount: 2,
        }),
        item(2, 'Offsite RSVPs', undefined, 1),
        item(3, 'Hiring tracker', 'Ada Park', 2),
        item(4, 'Weekly metrics', 'Lee Chen', 3, {
          currentVersion: 9,
          remixCount: 5,
        }),
        item(5, 'Support queue', undefined, 5),
        item(6, 'Launch checklist', 'Ada Park', 8, {
          currentVersion: 2,
          remixCount: 0,
        }),
        item(7, 'Customer map', 'Sam Ortiz', 12),
      ];

const TABS: ArtifactsTab[] = ['all', 'yours', 'shared', 'team'];

function Fixture() {
  const [attachHotkeys, hotkeyScope] = useHotkeyDOMScope('artifacts');
  const panel = {
    handle: { isFirst: () => true, isPopover: () => false },
    isPanelActive: () => true,
    splitHotkeyScope: hotkeyScope,
  } as unknown as SplitPanelContextType;
  const [tab, setTab] = createSignal<ArtifactsTab>('all');
  const [search, setSearch] = createSignal('');
  const [opened, setOpened] = createSignal('');
  const tabItems = () => ITEMS.filter((entry) => inTab(entry, tab()));
  const model: ArtifactsPageModel = {
    status: () => (STATE === 'loading' ? 'loading' : 'ready'),
    tabs: () =>
      TABS.map((id) => ({
        id,
        count: ITEMS.filter((entry) => inTab(entry, id)).length,
      })),
    tab,
    setTab,
    items: () => searchArtifacts(tabItems(), search()),
    tabTotal: () => tabItems().length,
    total: () => ITEMS.length,
    search,
    setSearch,
    retry: () => {},
    remixingId: () => undefined,
    open: (documentId) => setOpened(documentId),
    remix: (documentId) => setOpened(`remix:${documentId}`),
    askAgent: () => setOpened('ask-agent'),
  };

  return (
    <main class="flex h-dvh bg-page p-1.5 font-sans text-ink">
      <div class="flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border border-edge-muted bg-panel">
        <SplitPanelContext.Provider value={panel}>
          <div ref={attachHotkeys} class="flex min-h-0 flex-1">
            <ArtifactGalleryView model={model} />
          </div>
        </SplitPanelContext.Provider>
      </div>
      <output aria-label="Opened" class="sr-only">
        {opened()}
      </output>
    </main>
  );
}

const ROOT = document.getElementById('root');
if (ROOT) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(
    () => (
      <QueryClientProvider client={client}>
        <Fixture />
      </QueryClientProvider>
    ),
    ROOT
  );
}

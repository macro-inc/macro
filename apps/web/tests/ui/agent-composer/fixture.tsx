import '@fontsource-variable/inter';
import '../../../src/index.css';
import { ViewShell } from '@app/components/view-shell';
import { AgentSessionFrame } from '@app/features/agents-view/components/AgentSessionFrame';
import { ChatSessionInput } from '@app/features/agents-view/components/ChatComposer';
import { UnifiedModelSelector } from '@app/features/agents-view/model-selector';
import { AgentBlockLayout } from '@app/features/block-agent/component/AgentBlockLayout';
import type { SelectSessionConfigOption } from '@app/features/block-agent/state/session-config';
import { ChangesControllerProvider } from '@app/features/changes/context/changes-controller';
import { createPaneViewState } from '@app/features/changes/pane-view-state';
import { createChanges } from '@app/features/changes/primitives/create-changes';
import { createMockChangesContext } from '@app/features/changes/tests/mock-context';
import {
  ConnectorsOutageNotice,
  ReplacedConnectionsNotice,
} from '@app/features/settings/connections/outage-banner';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { PreviewFrame } from '@components/app/PreviewPanel';
import {
  type SplitBottomPanelRegistration,
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import { UserContextProvider } from '@core/context/user';
import { attachGlobalDOMScope, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { Panel } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';

type BannerMode = 'none' | 'reconnect' | 'outage' | 'preview' | 'both';
type TranscriptMode = 'empty' | 'long';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(params.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');

const host = params.get('host') ?? 'home';
const titlebar = params.get('titlebar') === '1';
const banner = (params.get('banner') ?? 'outage') as BannerMode;
const transcript = (params.get('transcript') ?? 'empty') as TranscriptMode;
// The height of a floating touch header over the session, as SplitPanel measures it.
const headerOffset = Number(params.get('offset') ?? 0);
// The real model selector, on a model with a thinking level set, in place of a stand-in label.
const modelSelector = params.get('model') === 'thinking';

const SIDEBAR_ITEMS = [
  { label: 'Macro Agent Test', meta: '3d', active: true },
  { label: 'Quarterly_Sample_Slides', meta: '' },
  { label: 'Hi', meta: '' },
  { label: 'Quick question', meta: '' },
  { label: 'Alex', meta: '' },
  { label: 'Jordan', meta: '' },
  { label: 'Sam', meta: '' },
];

const REPLACED_APPS = [
  { slug: 'notion', name: 'Notion' },
  { slug: 'google_drive', name: 'Google Drive' },
  { slug: 'slack', name: 'Slack' },
];

const LONG_TURNS = Array.from({ length: 12 }, (_, index) => index + 1);

const FIXTURE_MODELS = [{ id: 'claude-sonnet-5-5', label: 'Sonnet 5.5' }];

const FIXTURE_EFFORT: SelectSessionConfigOption = {
  id: 'effort',
  name: 'Thinking',
  description: null,
  category: 'thought_level',
  type: 'select',
  currentValue: 'medium',
  options: [
    { value: 'default', name: 'Default', description: null, group: null },
    { value: 'medium', name: 'Medium', description: null, group: null },
  ],
};

function FixtureModelSelector() {
  return (
    <UnifiedModelSelector
      state={{
        model: 'claude-sonnet-5-5',
        models: FIXTURE_MODELS,
        suggestedModels: FIXTURE_MODELS,
        effort: FIXTURE_EFFORT,
        defaultEffortValue: 'default',
        onModel: () => {},
        onEffort: () => {},
        onSpeed: () => {},
      }}
    />
  );
}

function createFixtureSplitPanel(
  splitHotkeyScope: string
): SplitPanelContextType {
  const [layoutRefs] = createStore<SplitPanelContextType['layoutRefs']>({});
  const [contentOffsetTop, setContentOffsetTop] = createSignal(headerOffset);
  const navigationCollapsed = createSignal(false);
  const mobileHeaderOwner = createSignal<symbol>();
  const headerMdControls = createSignal(0);
  const [titleFileMenuRef, setTitleFileMenuRef] =
    createSignal<HTMLDivElement>();
  const [titleFileMenuTrigger, setTitleFileMenuTrigger] =
    createSignal<() => void>();
  const [titleFileMenuActions, setTitleFileMenuActions] =
    createSignal<ReturnType<SplitPanelContextType['titleFileMenuActions']>>();
  const [bottomPanel] = createSignal<SplitBottomPanelRegistration>();

  return {
    isPanelActive: () => true,
    handle: {
      id: 'split-1',
      isFirst: () => true,
      content: () => ({ type: 'block', id: 'session-1', blockType: 'agent' }),
      adoptContentId: () => {},
      canGoBack: () => false,
      canGoForward: () => false,
      goBack: () => {},
      goForward: () => {},
      close: () => {},
      displayName: () => 'Home',
      setDisplayName: () => {},
      isSpotLight: () => false,
      toggleSpotlight: () => {},
      goBackTo: () => false,
      replace: () => {},
      lastNavigationSource: () => undefined,
      lastNavigationCause: () => undefined,
    } as never,
    setContentOffsetTop,
    contentOffsetTop,
    navigationCollapsed,
    splitHotkeyScope,
    splitRootHotkeyScope: splitHotkeyScope,
    bottomPanel,
    registerBottomPanel: () => () => {},
    headerCollapser: undefined as never,
    toolbarCollapser: undefined as never,
    layoutRefs,
    mobileHeaderOwner,
    headerMdControls,
    titleFileMenuRef,
    setTitleFileMenuRef,
    titleFileMenuTrigger,
    setTitleFileMenuTrigger,
    titleFileMenuActions,
    setTitleFileMenuActions,
    replaceOwnedSlot: (() =>
      () => {}) as SplitPanelContextType['replaceOwnedSlot'],
    panelSize: { width: 1000, height: 800 },
    panelRef: () => null,
    pointerTarget: () => undefined,
  };
}

/** Where `Transcript` starts its first row on touch: below whatever header covers it. */
function FixtureTranscriptStart() {
  const splitPanel = useSplitPanel();
  return (
    <div
      data-transcript-start
      style={{ height: `${(splitPanel?.contentOffsetTop() ?? 0) + 16}px` }}
    />
  );
}

function createFixtureChanges() {
  const context = createMockChangesContext({
    summary: undefined,
    patch: '',
    sessionId: 'session-1',
  });
  const [changesDismissed, setChangesDismissed] = createSignal<string>();
  return createChanges({
    context,
    view: createPaneViewState(),
    dismissed: [changesDismissed, setChangesDismissed],
  });
}

/** A conversation in the Agents view, whose main pads below its floating bars. */
function AgentsViewSession() {
  const controller = createFixtureChanges();
  return (
    <ViewShell.Root aside={false} resizable={false}>
      <ViewShell.Main class="overflow-hidden">
        <main class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden touch:pt-[calc(var(--mobile-content-inset-top,var(--safe-top,0px))+0.5rem)] touch:[&>*]:[--mobile-content-inset-top:0px]">
          <ChangesControllerProvider value={controller}>
            <AgentSessionFrame>
              <div
                data-session-host="agents"
                class="flex size-full min-h-0 flex-col"
              >
                <Show when={banner === 'outage'}>
                  <ConnectorsOutageNotice class="mx-4 mt-3 shrink-0" />
                </Show>
                <div class="min-h-0 flex-1" />
              </div>
            </AgentSessionFrame>
          </ChangesControllerProvider>
        </main>
      </ViewShell.Main>
    </ViewShell.Root>
  );
}

function SessionBlock() {
  const controller = createFixtureChanges();
  const [bannerDismissed, setBannerDismissed] = createSignal(false);

  return (
    <ChangesControllerProvider value={controller}>
      <AgentBlockLayout
        banners={
          <>
            <Show when={banner === 'preview' || banner === 'both'}>
              <div
                class="shrink-0 border-b border-edge bg-panel px-4 py-2 text-sm text-ink"
                aria-live="polite"
              >
                Agent is sharing a preview
              </div>
            </Show>
            <Show when={!bannerDismissed() && banner === 'outage'}>
              <ConnectorsOutageNotice
                class="mx-4 mt-3 shrink-0"
                onDismiss={() => setBannerDismissed(true)}
              />
            </Show>
            <Show
              when={
                !bannerDismissed() &&
                (banner === 'reconnect' || banner === 'both')
              }
            >
              <ReplacedConnectionsNotice
                apps={REPLACED_APPS}
                class="mx-4 mt-3 shrink-0"
                onDismiss={() => setBannerDismissed(true)}
              />
            </Show>
          </>
        }
        transcript={
          <div class="relative min-h-0 flex-1 overflow-y-auto">
            <FixtureTranscriptStart />
            <Show when={transcript === 'long'}>
              <div class="macro-message-width mx-auto flex flex-col gap-4 px-4 py-4">
                <For each={LONG_TURNS}>
                  {(turn) => (
                    <>
                      <div class="ml-auto max-w-[80%] rounded-full bg-ink px-4 py-2 text-sm text-page">
                        Turn {turn}: Check the agent session layout and verify
                        the composer stays visible.
                      </div>
                      <p class="text-sm leading-6 text-ink">
                        Checked turn {turn}. The transcript scrolls cleanly
                        while the composer stays docked at the bottom edge of
                        the session pane with its action row fully visible.
                      </p>
                    </>
                  )}
                </For>
              </div>
            </Show>
          </div>
        }
        composer={
          <ChatSessionInput
            // With the real selector, the composer's own hint, as a session passes none.
            {...(modelSelector
              ? {}
              : { placeholder: 'Message the agent, @mention anything' })}
            onSend={() => {}}
            onAttachFiles={() => {}}
            modelControl={
              <Show
                when={modelSelector}
                fallback={
                  <span class="px-2 text-xs text-ink-muted">Sonnet 4.6</span>
                }
              >
                <FixtureModelSelector />
              </Show>
            }
          />
        }
      />
    </ChangesControllerProvider>
  );
}

function App() {
  attachGlobalDOMScope(document.body);
  const [attachHotkeys, splitHotkeyScope] = useHotkeyDOMScope('split=1');
  const splitPanel = createFixtureSplitPanel(splitHotkeyScope);

  return (
    <div
      ref={attachHotkeys}
      class="relative flex h-dvh w-dvw flex-col bg-page text-ink"
      classList={{ 'pt-[40px]': titlebar }}
    >
      <Show when={titlebar}>
        <div
          data-desktop-title-bar
          class="absolute inset-x-0 top-0 flex h-[40px] items-center border-b border-edge-muted px-4 text-xs text-ink-muted"
        >
          Macro Desktop
        </div>
      </Show>
      <div class="flex min-h-0 flex-1">
        <aside class="flex w-12 shrink-0 flex-col items-center justify-end gap-4 border-r border-edge-muted bg-panel py-4 text-xs text-ink-muted">
          <span>?</span>
        </aside>
        <div class="min-h-0 flex-1 p-1.5">
          <SplitPanelContext.Provider value={splitPanel}>
            <Panel class="size-full rounded-lg bg-panel" depth={1}>
              <Panel.Body>
                <Show
                  when={host === 'home'}
                  fallback={
                    host === 'agents' ? (
                      <AgentsViewSession />
                    ) : (
                      <div
                        data-session-host="split"
                        class="flex size-full min-h-0 flex-col overflow-hidden"
                      >
                        <SessionBlock />
                      </div>
                    )
                  }
                >
                  <ViewShell.Root
                    aside={{ width: 260, min: 220, max: 360 }}
                    main={{ preferredWidth: 640, min: 224 }}
                    resizable={false}
                  >
                    <ViewShell.Aside class="flex flex-col bg-panel">
                      <div class="px-4 py-3 text-sm font-semibold text-ink">
                        Home
                      </div>
                      <div class="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto px-2 pb-2">
                        <For each={SIDEBAR_ITEMS}>
                          {(item) => (
                            <div
                              class="flex items-center justify-between rounded-lg px-3 py-2 text-sm"
                              classList={{
                                'bg-selected text-ink font-medium': item.active,
                                'text-ink-muted': !item.active,
                              }}
                            >
                              <span class="truncate">{item.label}</span>
                              <Show when={item.meta}>
                                <span class="text-xs text-ink-subtle">
                                  {item.meta}
                                </span>
                              </Show>
                            </div>
                          )}
                        </For>
                      </div>
                    </ViewShell.Aside>
                    <ViewShell.Main class="overflow-hidden">
                      <div
                        data-session-host="home"
                        class="flex size-full min-h-0"
                      >
                        <PreviewFrame
                          splitPanelContext={splitPanel}
                          headerLeading={
                            <span class="text-sm font-medium text-ink">
                              Home / Macro Agent Test
                            </span>
                          }
                        >
                          <SessionBlock />
                        </PreviewFrame>
                      </div>
                    </ViewShell.Main>
                  </ViewShell.Root>
                </Show>
              </Panel.Body>
            </Panel>
          </SplitPanelContext.Provider>
        </div>
      </div>
      {/* Where the touch composer floats, as in the app shell. */}
      <Show when={isTouchDevice()}>
        <FloatRegionHost />
      </Show>
    </div>
  );
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: { retry: false, enabled: false },
  },
});

const stubQuickAccess = {
  interactionForUser: () => undefined,
  useList: () => ({
    items: () => [],
    isLoading: () => false,
    hasMore: () => false,
    loadMore: () => {},
  }),
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
} as never;

const stubSplitLayout = {
  manager: {
    splits: () => [],
    getSplits: () => [],
    getSplitCount: () => 1,
    getVisibleSplitCount: () => 1,
    activeSplit: () => undefined,
    activeSplitId: () => undefined,
    openWithSplit: () => {},
    canAppendSplit: () => false,
    canSplit: () => false,
  },
} as never;

const stubChannelDirectory = {
  channels: () => [],
  lookup: () => ({ status: 'missing' }),
  isLoading: () => false,
  isReady: () => true,
  refresh: () => {},
} as never;

const stubSplitRouter = {
  entry: () => undefined,
  navigate: () => {},
} as never;

const root = document.getElementById('root');
if (root) {
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <AnalyticsContextProvider>
            <PosthogProvider>
              <ChannelDirectoryProvider directory={stubChannelDirectory}>
                <QuickAccessContextProvider value={stubQuickAccess}>
                  <SplitRouterProvider router={stubSplitRouter}>
                    <SplitLayoutContext.Provider value={stubSplitLayout}>
                      <MobileSettingsProvider>
                        <MemoryRouter>
                          <Route path="*" component={App} />
                        </MemoryRouter>
                      </MobileSettingsProvider>
                    </SplitLayoutContext.Provider>
                  </SplitRouterProvider>
                </QuickAccessContextProvider>
              </ChannelDirectoryProvider>
            </PosthogProvider>
          </AnalyticsContextProvider>
        </UserContextProvider>
      </QueryClientProvider>
    ),
    root
  );
}

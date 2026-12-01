// The real routine page and routines list, with their real sources and
// usage queries, over the scheduled-action and auth answers the spec routes
// (`data.ts`): no backend. `?view=list` shows the routines list, the routine
// page otherwise; `?tab=history` opens its Runs & Usage tab; `?dark` the dark
// theme; `?flag=off` mounts both as they are with routine usage off.
import '@fontsource-variable/inter';
import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { type PaneId, SplitRouter } from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  QuickAccessContextValue,
  QuickAccessList,
} from '@core/context/quickAccess/types';
import { UserContextProvider, useUserId } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { AgentSessionEntity } from '@entity/types/entity';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { Layer } from '@ui/components/Layer';
import { createSignal, type JSX, Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../../theme/themes/macro-dark';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { themeCssVars } from '../../../theme/utils/themeCssVars';
import type { RoutineDetailSlots } from '../../context/routine-slots';
import {
  createRoutineDetailSource,
  createRoutineListSource,
} from '../../queries/routine-sources';
import { createRoutinesUsage, createRoutineUsage } from '../../queries/usage';
import { RoutineApps } from '../../routine-apps';
import { RoutineTriggers } from '../../routine-triggers';
import { RoutineDetailView } from '../../views/routine-detail';
import { RoutinesListView } from '../../views/routines-list';
import { OWNER, ROUTINE_ID, RUN_SESSIONS } from './data';

const params = new URLSearchParams(location.search);
const dark = params.has('dark');
const usageOn = params.get('flag') !== 'off';

for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
document.documentElement.dataset.themeLight = String(!dark);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: OWNER,
  email: OWNER.replace('macro|', ''),
  authenticated: true,
});

declare global {
  interface Window {
    /** The routines and runs the page asked to open, in order. */
    usageFixtureOpened: string[];
  }
}
window.usageFixtureOpened = [];

// Navigation is recorded, not performed: the page is the fixture's alone.
setGlobalSplitManager({
  activeSplitId: () => undefined,
  openWithSplit: () => ({ status: 'unavailable' }),
} as unknown as SplitManager);

// The split header's menu reads the router; nothing here is claimed.
const ROUTER = {
  href: () => '',
  panes: () => [],
  entry: () => undefined,
  activatePane: () => {},
  claims: { register: () => () => {}, holderOf: () => undefined },
} as unknown as SplitRouter;
const PANE = 'routine-pane' as PaneId;

// The trigger editor's item pickers search Macro; nothing is there.
const EMPTY_LIST: QuickAccessList = {
  items: () => [],
  totalCount: () => 0,
  hasMore: () => false,
  isLoading: () => false,
  isLoadingMore: () => false,
  error: () => undefined,
  loadMore: async () => {},
};
const QUICK_ACCESS = {
  interactionForUser: () => undefined,
  useList: () => EMPTY_LIST,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
} as unknown as QuickAccessContextValue;

/** A run's agent conversation, named as the run list shows it. */
function sessionMetadata(id: string) {
  const name = RUN_SESSIONS[id];
  const entity: AgentSessionEntity = {
    id,
    name: name ?? 'Untitled run',
    ownerId: OWNER,
    updatedAt: new Date().toISOString(),
    type: 'agent_session',
    botId: 'bot',
    status: 'idle',
  };
  return () => ({ status: 'ready' as const, entity });
}

/** Stand-in for an editor the usage surfaces don't involve. */
function StandIn(props: { children: JSX.Element }) {
  return (
    <div class="rounded-lg border border-edge-muted px-3 py-2 text-sm text-ink-muted">
      {props.children}
    </div>
  );
}

const SLOTS: RoutineDetailSlots = {
  PromptEditor: (props) => <StandIn>{props.initialValue}</StandIn>,
  ExecutionPicker: () => <StandIn>Sonnet 5</StandIn>,
  Triggers: RoutineTriggers,
  Apps: RoutineApps,
  ConnectApp: () => null,
  createConnectedApps: () => () => new Set<string>(),
  createChatMetadata: sessionMetadata,
  createAgentMetadata: sessionMetadata,
};

/**
 * The touch page's header, which the app's `MobileHeader` draws into the
 * split's floating chrome; the fixture has no split, so it draws in place.
 */
function PhoneHeader(props: {
  name: string;
  headerActions?: JSX.Element;
  actions?: JSX.Element;
}) {
  return (
    <header class="flex h-14 items-center gap-2 px-3 pt-[var(--safe-top,0px)]">
      <Button variant="ghost" size="icon-md" aria-label="Back">
        <ArrowLeftIcon class="size-4" />
      </Button>
      <span class="min-w-0 flex-1 truncate text-sm font-medium text-ink">
        {props.name}
      </span>
      {props.headerActions}
      {props.actions}
    </header>
  );
}

function DetailPage() {
  const userId = useUserId();
  const source = createRoutineDetailSource(() => ROUTINE_ID, userId, {
    onError: () => {},
    onDuplicated: () => {},
    onKept: () => {},
  });
  const usage = usageOn ? createRoutineUsage(() => ROUTINE_ID) : undefined;
  return (
    <RoutineDetailView
      mobileHeader={(header) => <PhoneHeader {...header} />}
      source={source}
      userId={userId}
      defaultModel="anthropic/claude-sonnet-5"
      decisionsEnabled
      initialTab={params.get('tab') === 'history' ? 'history' : undefined}
      onBack={() => {}}
      onDelete={() => {}}
      onRename={() => {}}
      onCopyPrompt={async () => true}
      onOpenRoutine={(id) => window.usageFixtureOpened.push(id)}
      onOpenRun={(resource) => window.usageFixtureOpened.push(resource.id)}
      usage={usage}
      slots={SLOTS}
    />
  );
}

function ListPage() {
  const userId = useUserId();
  const source = createRoutineListSource(() => {});
  return (
    <RoutinesListView
      source={source}
      userId={userId}
      showTitle
      onCreate={() => {}}
      onOpen={(id) => window.usageFixtureOpened.push(id)}
      createUsage={usageOn ? createRoutinesUsage : undefined}
    />
  );
}

function Fixture() {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('routine-split');
  const [size, setSize] = createSignal({
    width: window.innerWidth,
    height: window.innerHeight,
  });
  addEventListener('resize', () =>
    setSize({ width: window.innerWidth, height: window.innerHeight })
  );
  // The pages read only these parts of their split.
  const panel = {
    handle: {
      id: 'routine-split',
      content: () => ({ type: 'component', id: 'routines' }),
      setDisplayName: () => {},
      isFirst: () => true,
      isPopover: () => false,
      canGoBack: () => false,
    },
    splitHotkeyScope: scopeId,
    isPanelActive: () => true,
    contentOffsetTop: () => 0,
    setContentOffsetTop: () => {},
    get panelSize() {
      return size();
    },
    layoutRefs: {},
  } as unknown as SplitPanelContextType;
  const layout = {
    manager: {
      registerOpenViews: () => () => {},
      findOpenView: () => undefined,
      splits: () => [],
      getVisibleSplitCount: () => 1,
    } as unknown as SplitManager,
  };
  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="fixed inset-0 bg-panel text-ink"
    >
      <div ref={attachSplit} class="@container/split size-full">
        <SplitLayoutContext.Provider value={layout}>
          <SplitPanelContext.Provider value={panel}>
            <SplitRouter.Scope pane={PANE}>
              <Switch>
                <Match when={params.get('view') === 'list'}>
                  <ListPage />
                </Match>
                <Match when={true}>
                  <DetailPage />
                </Match>
              </Switch>
            </SplitRouter.Scope>
          </SplitPanelContext.Provider>
        </SplitLayoutContext.Provider>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <AnalyticsContextProvider>
          <PosthogProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <QuickAccessContextProvider value={QUICK_ACCESS}>
                  <Layer>
                    <SplitRouterProvider router={ROUTER}>
                      <MemoryRouter>
                        <Route path="*" component={Fixture} />
                      </MemoryRouter>
                    </SplitRouterProvider>
                    <ImperativeDialogHost />
                    <ToastRegion />
                  </Layer>
                </QuickAccessContextProvider>
              </EmailLinksContextProvider>
            </UserContextProvider>
          </PosthogProvider>
        </AnalyticsContextProvider>
      </QueryClientProvider>
    ),
    root
  );

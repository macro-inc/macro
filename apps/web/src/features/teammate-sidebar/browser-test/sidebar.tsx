import '@fontsource-variable/inter';
import '../../../index.css';
import { analytics } from '@app/lib/analytics/analytics';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { type PaneId, SplitRouter } from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { BlockOrchestrator } from '@core/orchestrator';
import { EntityProvider } from '@entity';
import type { NotificationSource } from '@notifications';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { teamKeys } from '@queries/team/keys';
import { teamAgentKeys } from '@queries/team-agents/keys';
import { MutationUndoProvider } from '@queries/undo';
import type { ComputerStatus, ComputerUsage } from '@service-auth/computers';
import type {
  TeamAgent,
  TeamAgentCosts,
  TeamAgentMail,
  TeamAgentMailbox,
  TeamAgentMailPage,
} from '@service-auth/team-agents';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { currentCostMonth } from '../core/costs';
import { parseTeammatePane } from '../core/panes';
import {
  TeammateSidebarFrame,
  TeammateSidebarProvider,
  TeammateSidebarToggle,
} from '../views/teammate-sidebar';
import {
  AGENT,
  AGENT_NAME,
  CHANNEL_ID,
  COMPUTER_ID,
  EMPTY,
  params,
  TEAM_ID,
} from './stubs/data';

/**
 * The real sidebar (frame, header, panes) in a stand-in DM with Atlas, an
 * agent teammate, over data held in memory: nothing reaches a backend.
 * `?pane=tasks|computer|mail|access|costs`, `?state=empty`, `?width=<px>`
 * for the DM pane on desktop, `?dark`.
 */
const dark = params.has('dark');
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
document.documentElement.dataset.themeLight = String(!dark);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

analytics.posthog.init('local-browser-fixture', {
  api_host: location.origin,
  persistence: 'memory',
  advanced_disable_flags: true,
  capture_pageview: false,
  autocapture: false,
  disable_session_recording: true,
  bootstrap: {
    featureFlags: {
      'enable-passwords-v1': true,
      'fixture-flags-loaded': true,
    },
  },
});

// The desktop sidebar opens on the pane the test asks for.
localStorage.setItem('macro:pref:teammate-sidebar:open', 'true');
localStorage.setItem(
  'macro:pref:teammate-sidebar:pane',
  JSON.stringify(parseTeammatePane(params.get('pane')))
);

const agent: TeamAgent = {
  userId: AGENT,
  name: AGENT_NAME,
  jobDescription: 'Ops teammate: watches cloud costs and on-call',
  personality: '',
  status: 'running',
  teamId: TEAM_ID,
  computerId: COMPUTER_ID,
  createdBy: 'macro|wolf@example.test',
  createdAt: '2026-11-20T00:00:00Z',
};

// Everything the panes read is seeded and never stale; a query without a
// seed stays pending rather than reaching a backend.
queryClient.setDefaultOptions({
  queries: { staleTime: Number.POSITIVE_INFINITY, retry: false },
});
window.fetch = async () => Response.json({}, { status: 404 });

const computer = {
  id: COMPUTER_ID,
  name: 'Atlas’s computer',
  status: 'ready',
  size: 'standard',
  vcpus: 4,
  memoryGib: 8,
  diskGib: 100,
  harnessId: 'harness-1',
  poweredOn: true,
  purchasedBy: 'macro|wolf@example.test',
  catalogEntry: 'standard-v1',
  agentCount: 1,
  canRestore: false,
  canUndoCancel: false,
  createdAt: '2026-11-20T00:00:00Z',
} satisfies ComputerStatus;
queryClient.setQueryData(computerKeys.list.queryKey, [computer]);
const usage: ComputerUsage = {
  computerId: COMPUTER_ID,
  latest: { cpuPercent: 34, memoryBytes: 5.1 * 1024 ** 3 },
  points: Array.from({ length: 96 }, (_, index) => ({
    cpuPercent: 20 + ((index * 7) % 30),
    memoryBytes: (4 + (index % 10) / 10) * 1024 ** 3,
  })),
};
queryClient.setQueryData(computerKeys.usage.queryKey, [usage]);
queryClient.setQueryData(teamKeys.currentTeam.queryKey, {
  team: { id: TEAM_ID, name: 'Northwind' },
  members: [],
});

const address = 'atlas-7f2c@agents.macro.test';
const mailbox: TeamAgentMailbox = { address: EMPTY ? null : address };
queryClient.setQueryData(teamAgentKeys.mailbox(AGENT).queryKey, mailbox);
const mail: TeamAgentMail[] = [
  {
    id: 'mail-1',
    threadId: 't1',
    direction: 'inbound',
    from: 'data-team@northwind.test',
    to: [address],
    cc: [],
    subject: 'Re: Who owns export-nightly?',
    textBody:
      'Hi Atlas,\n\nexport-nightly is ours. It started writing full snapshots on Nov 3; we will switch it back to incremental today.\n\nThanks for catching it.',
    createdAt: '2026-12-01T15:40:00Z',
  },
  {
    id: 'mail-2',
    threadId: 't1',
    direction: 'outbound',
    from: address,
    to: ['data-team@northwind.test'],
    cc: [],
    subject: 'Who owns export-nightly?',
    textBody: 'Hi, NAT Gateway bytes went up 64% this month…',
    createdAt: '2026-12-01T14:58:00Z',
  },
  {
    id: 'mail-3',
    threadId: 't2',
    direction: 'inbound',
    from: 'billing@aws.test',
    to: [address],
    cc: [],
    subject: 'Your November invoice is ready',
    textBody: 'Your invoice for November is available.',
    createdAt: '2026-12-01T08:02:00Z',
  },
];
const page: TeamAgentMailPage = {
  messages: EMPTY
    ? []
    : mail.map(({ textBody, ...rest }) => ({
        ...rest,
        preview: textBody?.replace(/\s+/g, ' ').slice(0, 120) ?? null,
      })),
  nextCursor: null,
};
queryClient.setQueryData(teamAgentKeys.mail(AGENT).queryKey, {
  pages: [page],
  pageParams: [undefined],
});
for (const message of mail)
  queryClient.setQueryData(
    teamAgentKeys.mailMessage(AGENT, message.id).queryKey,
    message
  );

const at = (minutesAgo: number) =>
  new Date(Date.now() - minutesAgo * 60_000).toISOString();
queryClient.setQueryData(teamAgentKeys.workLog(AGENT).queryKey, {
  pages: [
    {
      entries: EMPTY
        ? []
        : [
            {
              id: 'log-tests',
              kind: 'tests',
              summary: '41 passed, 1 failed',
              detail: {
                outcome: 'failed',
                failing: ['exports the NAT report'],
              },
              links: [],
              occurredAt: at(5),
              taskId: 'ops-142',
            },
            {
              id: 'log-job',
              kind: 'job',
              summary: 'Finished "Find why the AWS bill jumped 18%"',
              detail: { event: 'finished' },
              links: [],
              occurredAt: at(12),
              taskId: 'ops-142',
            },
            {
              id: 'log-self',
              kind: 'selfChange',
              summary:
                'Changed PRINCIPLES.md: ask before emailing outside the team',
              detail: {
                cause: 'reflection 1',
                files: [{ path: 'PRINCIPLES.md', before: 'a', after: 'b' }],
              },
              links: [],
              occurredAt: at(40),
            },
            {
              id: 'log-takeover',
              kind: 'takeOver',
              summary: 'Wolf took over the computer for a CAPTCHA',
              links: [],
              occurredAt: at(55),
            },
          ],
      nextCursor: null,
    },
  ],
  pageParams: [undefined],
});

const month = currentCostMonth(new Date());
const today = new Date().getUTCDate();
const daysInMonth = new Date(
  Date.UTC(new Date().getUTCFullYear(), new Date().getUTCMonth() + 1, 0)
).getUTCDate();
const days = Array.from({ length: daysInMonth }, (_, index) => ({
  date: `${month}-${String(index + 1).padStart(2, '0')}`,
  modelCostCents:
    EMPTY || index + 1 > today ? 0 : [412, 655, 380, 921, 2154, 760][index % 6],
}));
const modelCostCents = days.reduce((sum, day) => sum + day.modelCostCents, 0);
const costs: TeamAgentCosts = {
  month,
  currency: 'usd',
  totalCostCents: modelCostCents,
  modelCostCents,
  // Agent session usage is uncounted, so most of it is not against the allowance.
  countedCostCents: EMPTY ? 0 : 245,
  days,
};
queryClient.setQueryData(teamAgentKeys.costs(AGENT, month).queryKey, costs);

const DM_PANE = 'dm-pane' as PaneId;
const ROUTER = {
  href: () => '',
  panes: () => [],
  entry: () => undefined,
  activatePane: () => {},
  claims: { register: () => () => {}, holderOf: () => undefined },
} as unknown as SplitRouter;

function Fixture() {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('dm-split');
  // The DM's split, as much of it as the panes read.
  const panel = {
    // Anything else the panes ask of the split registers nothing.
    handle: new Proxy(
      {
        id: 'dm-split',
        content: () => ({ type: 'channel', id: CHANNEL_ID }),
        setDisplayName: () => {},
        isFirst: () => true,
        isPopover: () => false,
        entryState: () => undefined,
      } as Record<string | symbol, unknown>,
      {
        get: (target, key) => (key in target ? target[key] : () => () => {}),
      }
    ),
    splitHotkeyScope: scopeId,
    isPanelActive: () => true,
    contentOffsetTop: () => 0,
    setContentOffsetTop: () => {},
    replaceOwnedSlot: <T,>(_name: string, factory: () => T) => factory(),
    panelSize: { width: window.innerWidth, height: window.innerHeight },
    layoutRefs: {},
    panelRef: () => document.body,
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
    <div ref={(element) => attachGlobalDOMScope(element)}>
      <SplitLayoutContext.Provider value={layout}>
        <div ref={attachSplit}>
          <SplitPanelContext.Provider value={panel}>
            <SplitRouter.Scope pane={DM_PANE}>
              <TeammateSidebarProvider channelId={CHANNEL_ID} teammate={agent}>
                <div
                  data-testid="pane"
                  class="flex flex-col overflow-hidden bg-panel text-ink not-touch:m-4 not-touch:rounded-xl not-touch:border not-touch:border-edge-frame touch:h-dvh"
                  style={
                    isTouchDevice()
                      ? undefined
                      : {
                          width: `${params.get('width') ?? 1100}px`,
                          height: '760px',
                        }
                  }
                >
                  <TeammateSidebarFrame>
                    <header class="flex h-12 shrink-0 items-center gap-2 border-b border-edge-muted px-4 touch:pt-2">
                      <span class="font-semibold">{AGENT_NAME}</span>
                      <span class="text-sm text-ink-muted">
                        {agent.jobDescription}
                      </span>
                      <span class="ml-auto">
                        <TeammateSidebarToggle />
                      </span>
                    </header>
                    <div class="flex flex-1 flex-col justify-end gap-3 p-4 text-sm">
                      <p>
                        <b>Wolf</b> Can you dig into why the AWS bill jumped
                        this month?
                      </p>
                      <p>
                        <b>{AGENT_NAME}</b> On it. I made a task and I’m
                        starting with Cost Explorer.
                      </p>
                    </div>
                  </TeammateSidebarFrame>
                </div>
              </TeammateSidebarProvider>
            </SplitRouter.Scope>
          </SplitPanelContext.Provider>
        </div>
      </SplitLayoutContext.Provider>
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
            <GlobalAppStateProvider
              notificationSource={
                {
                  mutedEntities: () => [],
                  notifications: () => [],
                } as unknown as NotificationSource
              }
              blockOrchestrator={{} as BlockOrchestrator}
            >
              <EntityProvider>
                <UserContextProvider>
                  <MutationUndoProvider>
                    <EmailLinksContextProvider>
                      <SplitRouterProvider router={ROUTER}>
                        <MemoryRouter>
                          <Route path="*" component={Fixture} />
                        </MemoryRouter>
                      </SplitRouterProvider>
                    </EmailLinksContextProvider>
                  </MutationUndoProvider>
                </UserContextProvider>
              </EntityProvider>
            </GlobalAppStateProvider>
          </PosthogProvider>
        </AnalyticsContextProvider>
      </QueryClientProvider>
    ),
    root
  );

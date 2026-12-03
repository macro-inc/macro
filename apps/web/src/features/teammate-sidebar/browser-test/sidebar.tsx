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
import { accountManagerKeys } from '@queries/account-managers/keys';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { teamKeys } from '@queries/team/keys';
import { teamAgentKeys } from '@queries/team-agents/keys';
import { useTeamAgentsQuery } from '@queries/team-agents/team-agents';
import { MutationUndoProvider } from '@queries/undo';
import type { ComputerStatus, ComputerUsage } from '@service-auth/computers';
import type {
  TeamAgent,
  TeamAgentCosts,
  TeamAgentMail,
  TeamAgentMailbox,
  TeamAgentMailPage,
} from '@service-auth/team-agents';
import type { AccountManagerPair } from '@service-storage/generated/schemas/accountManagerPair';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { type JSX, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { agentDraftChatHost } from '../../channels-view/components/agent-draft-chat-host';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { currentCostMonth } from '../core/costs';
import { parseTeammatePane } from '../core/panes';
import { useConversationName } from '../primitives/conversation-name';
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
  ME,
  params,
  TEAM_ID,
} from './stubs/data';

/**
 * The real sidebar (frame, header, panes) in a stand-in DM with Atlas, an
 * agent teammate, over data held in memory: nothing reaches a backend.
 * `?pane=tasks|computer|mail|access|costs`, `?state=empty`, `?mailbox=failed`, `?width=<px>`
 * for the DM pane on desktop, `?sidebar=<px>` for its width, `?mail=empty`, `?dark`, `?draft` for the agent creator's
 * draft DM in Chat's layout.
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
if (params.has('sidebar'))
  localStorage.setItem(
    'macro:pref:teammate-sidebar:width',
    JSON.stringify(Number(params.get('sidebar')))
  );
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
  createdAt: '2026-11-20T00:00:00Z',
  // Its picture was drawn from amber over dunes.
  portrait: { colour: 'amber', background: 'dunes' },
};

// Everything the panes read is seeded and never stale; a query without a
// seed stays pending rather than reaching a backend.
queryClient.setDefaultOptions({
  queries: { staleTime: Number.POSITIVE_INFINITY, retry: false },
});
// Edits from the head are answered with the agent as changed, and kept in
// `window.teammateEdits` for the tests to read.
const edits: unknown[] = [];
// Removals from the head's ⋯, in `window.teammateRemovals`; the team's
// agents read without the removed one after.
const removals: string[] = [];
Object.assign(window, { teammateEdits: edits, teammateRemovals: removals });
window.fetch = async (input, init) => {
  const url = typeof input === 'string' ? input : input.toString();
  if (init?.method === 'PATCH' && url.includes('/team_agents/')) {
    const body = JSON.parse(String(init.body)) as Partial<TeamAgent>;
    edits.push(body);
    return Response.json({ ...agent, ...body });
  }
  if (init?.method === 'DELETE' && url.includes('/team_agents/')) {
    removals.push(decodeURIComponent(url.split('/team_agents/')[1] ?? ''));
    return new Response(null, { status: 204 });
  }
  if ((init?.method ?? 'GET') === 'GET' && url.endsWith('/team_agents'))
    return Response.json({ agents: removals.length > 0 ? [] : [agent] });
  // `?picture`: the teammate has a stored picture.
  if (url.endsWith('/user/profile_pictures') && params.has('picture'))
    return Response.json({ pictures: [{ id: AGENT, url: PICTURE }] });
  return Response.json({}, { status: 404 });
};
// A stored picture: one amber pixel.
const PICTURE =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8v5ahHgAFgAJAnuUIPgAAAABJRU5ErkJggg==';
// The teammate's status changes, as the gateway's push changes it.
Object.assign(window, {
  setTeammateActivity: (line: string) =>
    queryClient.setQueryData(teamAgentKeys.list(TEAM_ID).queryKey, {
      agents: [
        {
          ...agent,
          activity: { line, kind: 'working', at: new Date().toISOString() },
        },
      ],
    }),
});

const computer = {
  id: COMPUTER_ID,
  name: 'Atlas’s computer',
  status: 'ready',
  vcpus: 4,
  memoryGib: 8,
  diskGib: 100,
  harnessId: 'harness-1',
  poweredOn: true,
  purchasedBy: 'macro|wolf@example.test',
  catalogEntry: 'standard-v1',
  agentCount: 1,
  createdAt: '2026-11-20T00:00:00Z',
} satisfies ComputerStatus;
queryClient.setQueryData(computerKeys.list.queryKey, [computer]);
queryClient.setQueryData(teamAgentKeys.list(TEAM_ID).queryKey, {
  agents: [agent],
});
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
  // The panes are owner and admin reads; `?viewer=member` sees it read only.
  members:
    params.get('viewer') === 'member' ? [] : [{ user_id: ME, role: 'owner' }],
});

// As long as the provider's addresses are, so a narrow panel has to wrap it.
const address = 'atlas_62f03b73@agents.deadsimplemail.test';
// `?mail=empty`: a ready mailbox that has had no mail yet.
const noMail = EMPTY || params.get('mail') === 'empty';
// `?mailbox=failed`: its setup failed at the provider's limit and is retried
// in five minutes.
const setupFailed = params.get('mailbox') === 'failed';
const mailbox: TeamAgentMailbox = {
  address: EMPTY || setupFailed ? null : address,
  setup: setupFailed
    ? {
        state: 'failed',
        reason: 'mailbox_limit',
        attempts: 2,
        retry_at: new Date(Date.now() + 5 * 60_000).toISOString(),
      }
    : EMPTY
      ? { state: 'pending' }
      : { state: 'ready' },
};
queryClient.setQueryData(teamAgentKeys.mailbox(AGENT).queryKey, mailbox);
// The agent asks to manage the viewer's account, unless `?manager=none`.
queryClient.setQueryData(accountManagerKeys.pair(AGENT).queryKey, {
  grant:
    params.get('manager') === 'none'
      ? null
      : {
          id: 'grant-1',
          managedUserId: ME,
          managerUserId: AGENT,
          requestedBy: 'manager',
          status: 'pending',
          createdAt: '2026-12-01T00:00:00Z',
          expiresAt: '2026-12-08T00:00:00Z',
        },
} satisfies AccountManagerPair);
// A designed newsletter that quotes the agent's question and signs off: its
// remote image must stay blocked, its quote and signature fold.
const newsletterHtml = `<style>
  .digest { font-family: Georgia, serif; color: #1f2933; }
  .digest h1 { color: #0b5394; font-size: 22px; margin: 0 0 8px; }
</style>
<div class="digest">
  <table width="560" cellpadding="0" cellspacing="0" style="background:#f4f7fb;border:1px solid #d9e2ec">
    <tr>
      <td style="padding:16px">
        <img src="https://images.newsletter-cdn.test/hero.png" alt="Weekly cost digest" width="528" height="120">
        <h1>Your weekly cost digest</h1>
        <p>Spend is <b style="color:#c0392b">up 18%</b> week over week.</p>
        <table width="100%" cellpadding="6" style="border-collapse:collapse">
          <tr style="background:#0b5394;color:#ffffff"><th align="left">Service</th><th align="right">This week</th></tr>
          <tr><td>NAT Gateway</td><td align="right">$1,240</td></tr>
          <tr><td>S3 requests</td><td align="right">$310</td></tr>
        </table>
      </td>
    </tr>
  </table>
  <div class="gmail_signature">The Cost Digest team<br>Unsubscribe any time.</div>
</div>
<div class="gmail_quote">
  <div>On Mon, Nov 30, Atlas wrote:</div>
  <blockquote>Can you add NAT Gateway to the weekly digest?</blockquote>
</div>`;

const mail: (TeamAgentMail & {
  htmlBody?: string;
  replylessHtmlBody?: string;
})[] = [
  {
    id: 'mail-4',
    threadId: 't3',
    direction: 'inbound',
    from: 'digest@cost-digest.test',
    to: [address],
    cc: [],
    subject: 'Your weekly cost digest',
    textBody:
      'Your weekly cost digest\n\nSpend is up 18% week over week.\n\nService      This week\nNAT Gateway  $1,240\nS3 requests  $310\n\n--\nThe Cost Digest team\nUnsubscribe any time.\n\nOn Mon, Nov 30, Atlas wrote:\n> Can you add NAT Gateway to the weekly digest?',
    htmlBody: newsletterHtml,
    replylessHtmlBody: newsletterHtml.slice(
      0,
      newsletterHtml.indexOf('<div class="gmail_quote">')
    ),
    createdAt: '2026-12-01T16:20:00Z',
  },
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
  messages: noMail
    ? []
    : mail.map(({ textBody, htmlBody, replylessHtmlBody, ...rest }) => ({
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

/** The DM's pane: framed at `?width=` on desktop, the whole screen on touch. */
function DmPane(props: { children: JSX.Element }) {
  return (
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
      {props.children}
    </div>
  );
}

/** The DM's title as its header reads it, live through a rename. */
function ConversationTitle() {
  const name = useConversationName(CHANNEL_ID, AGENT_NAME);
  return (
    <span data-testid="dm-title" class="font-semibold">
      {name()}
    </span>
  );
}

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
  // Read as the app reads it, so an edit from the head shows at once.
  const agents = useTeamAgentsQuery(
    () => TEAM_ID,
    () => true
  );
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
              <Show
                when={!params.has('draft')}
                fallback={
                  <TeammateSidebarProvider
                    channelId={CHANNEL_ID}
                    teammate={undefined}
                    draft={{
                      name: AGENT_NAME,
                      role: agent.jobDescription,
                      face: <span class="size-full rounded-full bg-accent" />,
                    }}
                  >
                    <DmPane>
                      {agentDraftChatHost({
                        title: <span class="font-semibold">{AGENT_NAME}</span>,
                        actions: <TeammateSidebarToggle />,
                        body: (
                          <p class="p-4 text-sm">
                            What should {AGENT_NAME} be called?
                          </p>
                        ),
                      })}
                    </DmPane>
                  </TeammateSidebarProvider>
                }
              >
                <TeammateSidebarProvider
                  channelId={CHANNEL_ID}
                  teammate={agents.isSuccess ? agents.data.agents[0] : agent}
                >
                  <DmPane>
                    <TeammateSidebarFrame>
                      <header class="flex h-12 shrink-0 items-center gap-2 border-b border-edge-muted px-4 touch:pt-2">
                        <ConversationTitle />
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
                  </DmPane>
                </TeammateSidebarProvider>
              </Show>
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

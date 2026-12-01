import '@app/index.css';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { CURSOR_BOT_PRINCIPAL_ID } from '@core/constant/cursorAgent';
import { MACRO_AGENT_PRINCIPAL_ID } from '@core/constant/macroAgent';
import { MACRO_CODER_PRINCIPAL_ID } from '@core/constant/macroCoder';
import { usePaywallState } from '@core/constant/PaywallState';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  QuickAccessContextValue,
  QuickAccessListOptions,
  UserItem,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazyNamed } from '@core/util/lazyNamed';
import { EntityProvider } from '@entity';
import { authKeys } from '@queries/auth/keys';
import { botProfileKeys } from '@queries/bots/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient as client } from '@queries/client';
import { teamKeys } from '@queries/team/keys';
import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For, Show, Suspense } from 'solid-js';
import { render } from 'solid-js/web';
import { buildAgentRoster } from '../core/roster';
import { NewChatPage, type StartConversation } from '../views/NewChatPage';

const PEOPLE: UserItem[] = [
  ['Macro', MACRO_AGENT_PRINCIPAL_ID, 'macro'],
  ['Cursor', CURSOR_BOT_PRINCIPAL_ID, 'cursor'],
  ['Macro Coding Agent', MACRO_CODER_PRINCIPAL_ID, 'coder'],
  ['Alex Rivera', 'macro|alex@example.com', 'alex@example.com'],
].map(([name, id, email], index) => ({
  kind: 'user',
  bucket: 'person',
  id,
  searchText: name,
  sortTimestamp: 1_000 - index,
  timestamps: {},
  data: { id, name, email },
}));

// The @ menu reads only people; every other bucket is empty.
const QUICK_ACCESS: QuickAccessContextValue = {
  useList: ((options?: QuickAccessListOptions<readonly ['person']>) => {
    const people = () => {
      if (!options?.buckets?.includes('person')) return [];
      const term = (options.searchTerm?.() ?? '').toLowerCase();
      return PEOPLE.filter((person) =>
        person.searchText.toLowerCase().includes(term)
      );
    };
    return {
      items: people,
      totalCount: () => people().length,
      hasMore: () => false,
      isLoading: () => false,
      isLoadingMore: () => false,
      error: () => undefined,
      loadMore: async () => {},
    };
  }) as QuickAccessContextValue['useList'],
  usesRecordSelection: () => false,
  usesSearchProjection: () => true,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

// Loaded only once a test opens it, as Layout does, so other tests stay light.
const Paywall = lazyNamed(() => import('../../paywall/Paywall'), 'Paywall');

const FREE_SUMMARY: AiUsageSnapshot = {
  tier: 'free',
  unlimited: false,
  payer: 'user',
  can_manage_billing: true,
  seats: 1,
  period_start: '2026-12-01T00:00:00Z',
  period_end: '2027-01-01T00:00:00Z',
  included_cents: 500,
  used_cents: 0,
  credits_consumed_cents: 0,
  credit_balance_cents: 0,
  overage_enabled: false,
  overage_limit_cents: 0,
  overage_charged_cents: 0,
  overage_suspended: false,
  uncovered_cents: 0,
  remaining_cents: 500,
};

const ROSTER = buildAgentRoster({
  agents: [],
  runtimes: [],
  cursorConnected: true,
  cursorNeedsConnection: false,
  macroDefaultModel: 'chat-default',
  cursorDefaultModel: 'cursor-default',
});

/** The Agents page's new-conversation composer, with a log of what it starts. */
function Fixture() {
  const [started, setStarted] = createSignal<StartConversation[]>([]);
  // A locked model opens the app's paywall, mounted here as Layout mounts it.
  const { paywallOpen } = usePaywallState();
  const agentName = (botId: string | undefined) =>
    ROSTER.find((agent) => agent.botId === botId)?.name ?? 'Macro';
  return (
    <main class="relative min-h-screen bg-page p-4 text-ink">
      <NewChatPage
        roster={ROSTER}
        rosterLoading={false}
        onStart={(start) => setStarted((all) => [...all, start])}
        onOpenRoster={() => {}}
      />
      {/* Phones float the composer into the app's bottom chrome, as Layout does. */}
      <Show when={isTouchDevice()}>
        <FloatRegionHost navigationEdge="bottom" />
      </Show>
      <Show when={paywallOpen()}>
        <Suspense>
          <Paywall />
        </Suspense>
      </Show>
      <section aria-label="Started" class="mx-auto mt-6 max-w-2xl text-sm">
        <For each={started()}>
          {(start) => (
            <p>
              Started {agentName(start.botId)}: {start.prompt}
            </p>
          )}
        </For>
      </section>
    </main>
  );
}

// The app's `touch:` styles read this attribute, which boot writes.
document.documentElement.dataset.touchDevice = String(
  window.matchMedia('(pointer: coarse)').matches
);
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
// EntityProvider installs the app's own client, so the profiles are seeded
// there for the mention chips to read; the outer provider shares it.
client.setDefaultOptions({ queries: { retry: false } });
// Mention chips show an agent's current name from its profile.
for (const person of PEOPLE) {
  if (!person.id.startsWith('bot|')) continue;
  client.setQueryData(
    botProfileKeys.detail(person.id.slice('bot|'.length)).queryKey,
    { name: person.data.name, avatarUrl: undefined, deleted: false }
  );
}
// `?plan=free` seeds a free user's Macro catalog, in which discovery lists only
// the free model. It is seeded, not routed: without a session token the
// harness's service client never sends the request.
if (new URLSearchParams(location.search).get('plan') === 'free') {
  // The paywall reads the plan and team; without them it only says it is
  // loading. A free account outside any team.
  client.setQueryData(teamKeys.currentTeam.queryKey, null);
  client.setQueryData(authKeys.aiBillingSummary.queryKey, FREE_SUMMARY);
  client.setQueryData(['agent-models', 'load', null, 'in-memory', null], {
    status: 'available',
    currentModel: 'google/gemini-4-hydrogen',
    models: [
      {
        id: 'google/gemini-4-hydrogen',
        name: 'Gemini 4 Hydrogen',
        description: null,
        group: null,
      },
    ],
  });
}
render(
  () => (
    <QueryClientProvider client={client}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <EntityProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <QuickAccessContextProvider value={QUICK_ACCESS}>
                    <MobileSettingsProvider>
                      <MemoryRouter>
                        <Route path="*" component={Fixture} />
                      </MemoryRouter>
                    </MobileSettingsProvider>
                  </QuickAccessContextProvider>
                </ChannelDirectoryProvider>
              </EmailLinksContextProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  root
);

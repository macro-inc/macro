import '@app/index.css';
import { AgentInput } from '@app/features/block-agent/ui/AgentInput';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type { QuickAccessContextValue } from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EntityProvider } from '@entity';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient as client } from '@queries/client';
import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { createChatUsage } from '../../usage/chat-usage';
import { ChatSessionInput } from '../components/ChatComposer';
import { buildAgentRoster } from '../core/roster';
import { UnifiedModelSelector } from '../model-selector';
import '../agents-view.css';

// Mentions are not under test: an empty Quick Access source.
const QUICK_ACCESS: QuickAccessContextValue = {
  useList: (() => ({
    items: () => [],
    totalCount: () => 0,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  })) as QuickAccessContextValue['useList'],
  usesRecordSelection: () => false,
  usesSearchProjection: () => true,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

const params = new URLSearchParams(location.search);
// `?block` mounts the composer of a session opened as a split block; otherwise
// the Agents view's session composer. `?agent` runs the session on a custom
// agent, whose trigger names the agent and then the model. `?busy` starts with an empty draft while
// the agent works, so Stop shows in place of Send.
const BLOCK = params.has('block');
const BUSY = params.has('busy');
const AGENT = params.has('agent')
  ? buildAgentRoster({
      agents: [],
      runtimes: [],
      cursorConnected: true,
      cursorNeedsConnection: false,
      cursorDefaultModel: 'cursor-default',
    }).find((agent) => agent.harness === 'cursor')
  : undefined;
const DRAFT = BUSY ? '' : 'Hello';
// `?usage=low` or `?usage=out` shows AI usage running low or out; otherwise
// 40% of the month is used. The composers show it beside the model control as
// a session does, and the notice above.
const USAGE = params.get('usage');
const USED_CENTS = USAGE === 'out' ? 1_000 : USAGE === 'low' ? 850 : 400;
const USAGE_SUMMARY: AiUsageSnapshot = {
  tier: 'premium',
  unlimited: false,
  payer: 'macro|fixture',
  can_manage_billing: true,
  seats: 1,
  period_start: '2026-12-01T00:00:00Z',
  period_end: '2027-01-01T00:00:00Z',
  included_cents: 1_000,
  used_cents: USED_CENTS,
  credits_consumed_cents: 0,
  credit_balance_cents: 0,
  overage_enabled: false,
  overage_limit_cents: 0,
  overage_charged_cents: 0,
  overage_suspended: false,
  uncovered_cents: 0,
  remaining_cents: 1_000 - USED_CENTS,
  ...(USAGE === 'out' ? { blocked_reason: 'allowance_exhausted' } : {}),
};
const MODEL = 'openrouter/anthropic/claude-opus-5-5-extended-thinking-preview';
const MODEL_NAME =
  'Claude Opus 5.5 Extended Thinking Preview (OpenRouter, 1M context)';

/** A session composer whose model, effort and speed all show on its trigger. */
function Fixture() {
  const usage = createChatUsage();
  const selector = (
    <UnifiedModelSelector
      state={{
        model: MODEL,
        agent: AGENT,
        models: [{ id: MODEL, label: MODEL_NAME }],
        suggestedModels: [{ id: MODEL, label: MODEL_NAME }],
        effort: {
          id: 'effort',
          name: 'Effort',
          description: null,
          category: 'thought_level',
          type: 'select',
          currentValue: 'max',
          options: [
            { value: 'low', name: 'Low', description: null, group: null },
            { value: 'max', name: 'Maximum', description: null, group: null },
          ],
        },
        defaultEffortValue: 'low',
        speeds: ['standard', 'fast'],
        speedValue: 'fast',
        onModel: () => {},
        onEffort: () => {},
        onSpeed: () => {},
      }}
    />
  );
  const control = (
    <div class="flex min-w-0 items-center gap-[3.75px]">
      {usage.meter()}
      <div class="min-w-0">{selector}</div>
    </div>
  );
  const props = {
    busy: BUSY,
    onStop: () => {},
    onSend: () => {},
    onAttachFiles: () => {},
    commands: () => [],
    modelName: MODEL_NAME,
    modelControl: control,
  };
  return (
    <main class="agents-scope flex min-h-screen flex-col justify-end bg-page p-4 text-ink">
      <div data-testid="composer-host" class="mx-auto w-full max-w-2xl">
        {usage.notice()}
        {BLOCK ? (
          <AgentInput {...props} initialInput={DRAFT} />
        ) : (
          <ChatSessionInput {...props} initialInput={DRAFT} />
        )}
      </div>
    </main>
  );
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
client.setDefaultOptions({ queries: { retry: false } });
client.setQueryData(authKeys.aiBillingSummary.queryKey, USAGE_SUMMARY);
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

import '@app/index.css';
import { AgentInput } from '@app/features/block-agent/ui/AgentInput';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type { QuickAccessContextValue } from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EntityProvider } from '@entity';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient as client } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { createChatUsage } from '../../usage/chat-usage';
import { ChatSessionInput } from '../components/ChatComposer';
import { buildAgentRoster } from '../core/roster';
import { UnifiedModelSelector } from '../model-selector';
import { startLiveUsage } from './live-usage';
import { seedAiUsage } from './usage-fixture';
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
// `?usage=low` or `?usage=out` shows AI usage running low or out; the
// composers show it beside the model control as a session does.
const USAGE = params.get('usage');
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
    <div class="flex min-w-0 items-center gap-1">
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
// `?light` shows the light theme; otherwise the default dark one.
if (new URLSearchParams(location.search).has('light'))
  applyTheme('Macro Light');
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
client.setDefaultOptions({ queries: { retry: false } });
seedAiUsage(client, USAGE);
// `?live=<user>` signs the page in as that teammate on a scripted server that
// pushes AI usage over the app's realtime subscriptions.
const LIVE = params.get('live');
if (LIVE) startLiveUsage(LIVE);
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

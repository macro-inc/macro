import '@fontsource-variable/inter';
import '@app/index.css';
import { TeammateSidebarStateProvider } from '@app/features/teammate-sidebar/context/teammate-sidebar';
import { ChannelDetailTopBar } from '@channel/Channel/ChannelDetail';
import { ChannelTabProvider } from '@channel/Channel/ChannelTabContext';
import type { ChannelTabId } from '@channel/Channel/channel-tabs';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { TeamAgent } from '@service-auth/team-agents';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { AGENT, AGENT_NAME, CHANNEL_ID } from './stubs/dm';

/**
 * The real DM top bar (`ChannelDetailTopBar`) for a DM with an agent
 * teammate (`?agent=offline|working|long|idle`, see `stubs/team-agent-status`);
 * `stubs/` stand in for the queries.
 * `?width=<px>` sizes the pane, `?theme=dark`, `?teammate` puts the
 * teammate side panel's state around it, as a teammate DM has, so its
 * toggle shows.
 */
const params = new URLSearchParams(location.search);
// As boot does: a phone gets the touch header and the `touch:` styles.
document.documentElement.dataset.touchDevice = String(isTouchDevice());
document.documentElement.dataset.themeLight = String(
  params.get('theme') !== 'dark'
);
const theme = params.get('theme') === 'dark' ? macroDarkTheme : macroLightTheme;
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

// Nothing here may reach a backend.
const queryClient = new QueryClient({
  defaultOptions: { queries: { enabled: false, retry: false } },
});

const TEAMMATE: TeamAgent = {
  userId: AGENT,
  name: AGENT_NAME,
  jobDescription: 'Ops teammate',
  personality: '',
  status: 'running',
  teamId: 'team-1',
  createdAt: '2026-11-20T00:00:00Z',
};

function Fixture() {
  const [tab, setTab] = createSignal<ChannelTabId>('messages');
  const [open, setOpen] = createSignal(true);
  return (
    <div class="min-h-screen bg-page p-4 text-ink">
      <div
        data-testid="pane"
        class="overflow-hidden rounded-xl border border-edge-frame bg-panel"
        style={{ width: `${params.get('width') ?? 600}px` }}
      >
        <ChannelTabProvider activeTab={tab} setActiveTab={setTab}>
          <Show
            when={params.has('teammate')}
            fallback={
              <ChannelDetailTopBar channelId={CHANNEL_ID} fallbackName="Eve" />
            }
          >
            <TeammateSidebarStateProvider
              value={{
                teammate: () => TEAMMATE,
                draft: () => undefined,
                harnessId: () => undefined,
                channelId: () => CHANNEL_ID,
                isOpen: open,
                setOpen,
                setNarrow: () => {},
                pane: () => 'tasks',
                setPane: () => {},
              }}
            >
              <ChannelDetailTopBar channelId={CHANNEL_ID} fallbackName="Eve" />
            </TeammateSidebarStateProvider>
          </Show>
        </ChannelTabProvider>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );

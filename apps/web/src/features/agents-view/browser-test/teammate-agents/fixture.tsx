import '@fontsource-variable/inter';
import '../../../../index.css';
import {
  openAgentDraftId,
  settleAgentDraft,
  updateAgentDraft,
} from '@app/features/agent-creator/primitives/agent-drafts';
import { analytics } from '@app/lib/analytics/analytics';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { teamKeys } from '@queries/team/keys';
import { teamAgentKeys } from '@queries/team-agents/keys';
import type { TeamAgent } from '@service-auth/team-agents';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { themeCssVars } from '../../../theme/utils/themeCssVars';
import { TeammateAgentsSection } from '../../views/agents-sidebar/teammate-agents-section';
import { agentId, ago, ME, params, TEAM_ID } from './stubs/data';

/**
 * The real Agents section of the Agents sidebar over the team's agent teammates
 * held in memory: nothing reaches a backend. `?search=<text>` filters it.
 * + opens an agent being invited, as the Agents view does; the page's
 * `window.agentDraft` names it as the creator would, and adds it.
 */
for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
document.documentElement.dataset.themeLight = 'true';
// The same touch variant switch as the app entry point.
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
      'enable-agent-teammates': true,
      'fixture-flags-loaded': true,
    },
  },
});

function teammate(
  name: string,
  fields: Partial<TeamAgent> & Pick<TeamAgent, 'createdAt'>
): TeamAgent {
  return {
    userId: agentId(name),
    name,
    teamId: TEAM_ID,
    status: 'running',
    computerId: `computer-${name}`,
    jobDescription: `${name}'s job`,
    personality: '',
    ...fields,
  };
}

const agents: TeamAgent[] = [
  teammate('Ada', { createdAt: ago(60 * 24 * 9) }),
  teammate('Bo', { createdAt: ago(60 * 24 * 8) }),
  teammate('Cy', {
    createdAt: ago(60 * 24 * 7),
    activity: {
      kind: 'working',
      line: 'Drafting the release notes',
      at: ago(1),
    },
  }),
  teammate('Di', { createdAt: ago(60 * 24 * 6), status: 'unhealthy' }),
  teammate('Ed', { createdAt: ago(60 * 24 * 5), status: 'provisioning' }),
  teammate('Flo', { createdAt: ago(60 * 24 * 4) }),
  teammate('Gus', { createdAt: ago(60 * 24 * 3) }),
];

queryClient.setQueryData(teamKeys.currentTeam.queryKey, {
  team: { id: TEAM_ID, name: 'Northwind' },
  // An owner, or `?role=member`.
  members: [{ user_id: ME, role: params.get('role') ?? 'owner' }],
});
// Removals from a row's ⋯, in `window.teammateRemovals`; the team's agents
// read without them after.
const removals: string[] = [];
Object.assign(window, { teammateRemovals: removals });
window.fetch = async (input, init) => {
  const url = typeof input === 'string' ? input : input.toString();
  if (init?.method === 'DELETE' && url.includes('/team_agents/')) {
    removals.push(decodeURIComponent(url.split('/team_agents/')[1] ?? ''));
    return new Response(null, { status: 204 });
  }
  if ((init?.method ?? 'GET') === 'GET' && url.endsWith('/team_agents'))
    return Response.json({
      agents: agents.filter((agent) => !removals.includes(agent.userId)),
    });
  return Response.json({}, { status: 404 });
};
queryClient.setQueryData(teamAgentKeys.list(TEAM_ID).queryKey, { agents });
queryClient.setQueryData(computerKeys.rollout.queryKey, { enabled: true });

// What the section asked to show: a channel, or a teammate without a DM.
const [shown, setShown] = createSignal('none');

declare global {
  interface Window {
    agentDraft: {
      name: (name: string) => void;
      add: (channelId: string) => void;
    };
  }
}
window.agentDraft = {
  name: (name) => updateAgentDraft(openAgentDraftId(), { name }),
  add: (channelId) => {
    const id = openAgentDraftId();
    settleAgentDraft(id, channelId);
    setShown(channelId);
  },
};

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <EmailLinksContextProvider>
              <aside class="m-4 flex w-[320px] flex-col rounded-xl border border-edge-frame bg-panel py-2 text-ink">
                <TeammateAgentsSection
                  search={params.get('search') ?? ''}
                  activeChannelId={shown()}
                  onOpenChannel={setShown}
                  onOpenTeammate={(userId) => setShown(`teammate:${userId}`)}
                  onInvite={() => setShown(openAgentDraftId())}
                />
              </aside>
              <output data-testid="selected">{shown()}</output>
            </EmailLinksContextProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);

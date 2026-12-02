import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { enablePersonifiedAgents } from '@core/constant/featureFlags';
import { Match, Switch } from 'solid-js';
import { AgentsViewSkeleton } from './agents-view-skeleton';
import { parseAgentDmRoute, parseAgentsRoute } from './core/route';
import { AgentsView } from './views/AgentsView';

export const AgentsRouteView = withAuth(() => {
  const panel = useSplitPanelOrThrow();
  const inlinePreviewLayout = useInlinePreviewLayout();
  useViewRestoration();
  const personifiedAgents = useFeatureFlag(enablePersonifiedAgents);
  const requested = () => {
    const content = panel.handle.content();
    if (content.type === 'component' && content.id === 'routines') return;
    return content.type === 'component' &&
      typeof content.params?.agentsRoute === 'string'
      ? content.params.agentsRoute
      : content.id;
  };
  const route = () => {
    const id = requested();
    return id ? parseAgentsRoute(id) : undefined;
  };
  const dm = () => {
    const id = requested();
    return id ? parseAgentDmRoute(id) : undefined;
  };
  // A DM beside the Agents sidebar is the flagged desktop prototype; anywhere
  // else its link opens the channel itself. A flag still loading is not off.
  const dmElsewhere = () => {
    const flag = personifiedAgents();
    if (flag.loading) return undefined;
    return !inlinePreviewLayout() || !flag.enabled ? dm() : undefined;
  };
  usePageViewTracking('agents');
  return (
    <Switch
      fallback={<AgentsView route={route()} dmChannelId={dm()?.channelId} />}
    >
      {/* Until the flag answers, a DM route shows nothing rather than the
          in-pane DM a flag that turns out off would never allow. */}
      <Match when={dm() && personifiedAgents().loading}>{null}</Match>
      <Match when={dmElsewhere()}>
        {(current) => (
          <RedirectSplit
            mergeHistory
            to={{ type: 'channel', id: current().channelId }}
          />
        )}
      </Match>
      <Match when={!inlinePreviewLayout() && route()}>
        {(current) => (
          <RedirectSplit
            mergeHistory
            to={{
              type:
                current().conversation.type === 'agent_session'
                  ? 'agent'
                  : 'chat',
              id: current().conversation.id,
            }}
          />
        )}
      </Match>
    </Switch>
  );
}, AgentsViewSkeleton);

import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { Match, Switch } from 'solid-js';
import { AgentsViewSkeleton } from './agents-view-skeleton';
import { parseAgentDmRoute, parseAgentsRoute } from './core/route';
import { AgentsView } from './views/AgentsView';

export const AgentsRouteView = withAuth(() => {
  const panel = useSplitPanelOrThrow();
  const inlinePreviewLayout = useInlinePreviewLayout();
  useViewRestoration();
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
  usePageViewTracking('agents');
  return (
    <Switch
      fallback={<AgentsView route={route()} dmChannelId={dm()?.channelId} />}
    >
      {/* A DM beside the Agents sidebar needs room for both; anywhere else
          its link opens the channel itself. */}
      <Match when={!inlinePreviewLayout() && dm()}>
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

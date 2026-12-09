import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { createEffect, Match, on, Switch } from 'solid-js';
import { shouldCaptureAgentsRoute } from '../agent-creator/leave-agent-creator';
import {
  agentDraft,
  isAgentDraftId,
  openAgentDraftId,
} from '../agent-creator/primitives/agent-drafts';
import { AgentsViewSkeleton } from './agents-view-skeleton';
import {
  agentDmRouteId,
  parseAgentDmRoute,
  parseAgentsRoute,
} from './core/route';
import { AgentsView } from './views/AgentsView';

export const AgentsRouteView = withAuth(() => {
  const panel = useSplitPanelOrThrow();
  const inlinePreviewLayout = useInlinePreviewLayout();
  useViewRestoration(undefined, { shouldCapture: shouldCaptureAgentsRoute });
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
  // An agent being invited lives in its tab's memory, so one a reload or a
  // restored layout names is unknown here: invite afresh in its place.
  createEffect(
    on(
      () => dm()?.channelId,
      (channelId) => {
        if (!channelId || !isAgentDraftId(channelId) || agentDraft(channelId))
          return;
        // In the unknown one's history entry, so Back doesn't return to it.
        panel.handle.replace({
          next: { type: 'component', id: agentDmRouteId(openAgentDraftId()) },
          mergeHistory: true,
        });
      }
    )
  );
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

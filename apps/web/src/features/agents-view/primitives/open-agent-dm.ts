import { t } from '@app/lib/i18n';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { useGetOrCreateDirectMessageMutation } from '@queries/channel/get-or-create-dm';
import { createSignal } from 'solid-js';
import { agentDmRouteId } from '../core/route';

/**
 * Opening an agent's direct message beside the Agents sidebar: the channel is
 * found or created the way a persona's Message action does, then shown as the
 * workspace's own history entry, so Back returns to what was open before.
 */
export function createOpenAgentDm(options: {
  layout: Pick<SplitManager, 'openWithSplit'>;
  /** The id of the content the workspace shows now. */
  currentId: () => string;
}) {
  const mutation = useGetOrCreateDirectMessageMutation();
  // Each open asks the channel input to take focus again.
  const [focusRequest, setFocusRequest] = createSignal(0);
  // Only the agent asked for last is shown, however the answers arrive.
  let latestRequest = 0;

  const show = (channelId: string) => {
    setFocusRequest((request) => request + 1);
    const id = agentDmRouteId(channelId);
    if (options.currentId() === id) return;

    const result = options.layout.openWithSplit(
      { type: 'component', id },
      { referredFrom: 'agents' }
    );
    if (result.status === 'reused' && result.owner !== result.sourceOwner)
      toast.alert(t('agentWork.contentAlreadyOpen'));
  };

  const openDm = async (botId: string) => {
    const request = ++latestRequest;
    // Something opened meanwhile (Routines, a conversation) keeps its place.
    const origin = options.currentId();

    try {
      const dm = await mutation.mutateAsync({ recipient_id: `bot|${botId}` });
      if (request === latestRequest && options.currentId() === origin)
        show(dm.channel_id);
    } catch {
      if (request === latestRequest)
        toast.failure(t('agentWork.agentDmOpenFailed'));
    }
  };

  return {
    open: (botId: string) => fireAndForget(openDm(botId), 'agents-view'),
    focusRequest,
  };
}

import { beginInteraction } from '@app/observability/flow';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useLocation, useNavigate } from '@solidjs/router';
import { useCallContextOptional } from '../CallContext';
import { getActiveMeetingPath, getMeetingShareToken } from '../call-link';
import { openChannelCallTab } from '../open-channel-call-tab';
import { useLeaveActiveCall } from './use-leave-active-call';

/** Navigation and leave always use the owner of the current media session. */
export function useActiveCallCompanion() {
  const call = useCallContextOptional();
  const { meeting, canLeave, leave } = useLeaveActiveCall();
  const navigate = useNavigate();
  const location = useLocation();
  const inCallView = () => {
    const active = meeting();
    if (active)
      return getMeetingShareToken(location.pathname) === active.shareToken;
    return call?.isCallPage() ?? false;
  };
  const inChannel = () => {
    if (meeting()) return false;
    const channelId = call?.activeChannelId();
    if (!channelId) return false;
    const content = globalSplitManager()?.activeSplit()?.content();
    return content?.type === 'channel' && content.id === channelId;
  };
  const open = async () => {
    const interaction = beginInteraction('call.return', {
      attributes: { 'call.id': call?.activeCallId() ?? '' },
      closeOnJoin: true,
    });
    try {
      const active = meeting();
      if (active) {
        navigate(getActiveMeetingPath(active.shareToken));
        return;
      }
      const channelId = call?.activeChannelId();
      if (channelId) await openChannelCallTab(channelId);
    } finally {
      interaction.end();
    }
  };
  return { open, canLeave, leave, inCallView, inChannel };
}

import { isAgentDraftId } from '@app/features/agent-creator/primitives/agent-drafts';
import { AGENT_SCREEN_ROUTE_ID } from '@app/features/agent-screen/core/route';
import { t } from '@app/lib/i18n';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import { createSignal } from 'solid-js';
import { agentDmRouteId } from '../core/route';

/**
 * Opening an agent teammate's DM beside the Agents sidebar, as the
 * workspace's own history entry so Back returns to what was open before
 * (after #12978's agent DMs). A teammate without a DM yet gets one first.
 */
export function createOpenTeammateDm(options: {
  layout: Pick<SplitManager, 'openWithSplit'>;
  /** Every split on screen, to close one that doesn't belong beside a DM. */
  splits: Pick<SplitManager, 'splits' | 'removeSplit'>;
  /** The id of the content the workspace shows now. */
  currentId: () => string;
}) {
  // Each open asks the channel input to take focus again.
  const [focusRequest, setFocusRequest] = createSignal(0);
  // Only the teammate asked for last is shown, however the answers arrive.
  let latestRequest = 0;

  const show = (channelId: string) => {
    latestRequest++;
    setFocusRequest((request) => request + 1);
    const id = agentDmRouteId(channelId);
    if (options.currentId() === id) return;
    // An agent being invited has no computer: a teammate's screen open
    // beside the last DM isn't its.
    if (isAgentDraftId(channelId))
      for (const split of options.splits.splits())
        if (split.content.id === AGENT_SCREEN_ROUTE_ID)
          options.splits.removeSplit(split.id);

    const result = options.layout.openWithSplit(
      { type: 'component', id },
      { referredFrom: 'agents' }
    );
    if (result.status === 'reused' && result.owner !== result.sourceOwner)
      toast.alert(t('nav.contentAlreadyOpen'));
  };

  const openTeammate = (agentUserId: string) => {
    const request = ++latestRequest;
    // Something opened meanwhile (Routines, a conversation) keeps its place.
    const origin = options.currentId();
    fireAndForget(
      openTeamAgentDirectMessage(agentUserId, (content) => {
        if (request !== latestRequest || options.currentId() !== origin) return;
        if (content.type === 'channel') show(content.id);
      }),
      'agents-view.teammate-dm'
    );
  };

  return { show, openTeammate, focusRequest };
}

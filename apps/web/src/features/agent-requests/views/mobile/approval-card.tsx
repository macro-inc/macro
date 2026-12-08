import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { ApprovalCard } from '../../components/approval-card';
import { useAgentRequestsContext } from '../../context/agent-requests-context';
import type { ApprovalRequestEvent } from '../../core/request';
import { createApprovalCard } from '../../primitives/approval-card';

/**
 * An agent asking approval, on touch: the card spans the width, with Approve
 * and Decline sharing its last line.
 */
export function MobileAgentApprovalCard(props: {
  eventId: string;
  request: ApprovalRequestEvent;
}) {
  const context = useAgentRequestsContext();
  const card = createApprovalCard(context, () => props.request);
  const screenshotUrl = () => {
    const shot = props.request.screenshot;
    return shot ? context.screenshotUrl(shot.fileId) : undefined;
  };
  return (
    <div
      class="py-1.5 pl-(--message-padding-x) pr-2"
      data-system-activity={props.eventId}
      data-agent-request={props.request.requestId}
    >
      <ApprovalCard
        request={props.request}
        agentName={card.agentName()}
        face={context.agentFace(props.request.agentUserId)}
        state={card.state()}
        waitingFor={card.waitingFor()}
        answeredByName={card.answeredByName()}
        screenshotUrl={screenshotUrl()}
        actions={
          <>
            <Button
              size="sm"
              variant="primary"
              class="min-w-0 flex-1"
              disabled={card.busy()}
              onClick={() =>
                fireAndForget(card.approve(), 'agent-request-approve')
              }
            >
              {t('agentRequests.approve')}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              class="min-w-0 flex-1"
              disabled={card.busy()}
              onClick={() =>
                fireAndForget(card.decline(), 'agent-request-approval-decline')
              }
            >
              {t('agentRequests.decline')}
            </Button>
          </>
        }
      />
    </div>
  );
}

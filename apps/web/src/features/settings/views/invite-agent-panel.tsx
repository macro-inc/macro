import { fireAndForget } from '@core/util/fireAndForget';
import { useComputerOfferQuery } from '@queries/computers/computers';
import {
  openAgentDirectMessage,
  openBilling,
} from '../../notifications/computer-setup-toast';
import { InviteAgentForm } from '../components/invite-agent-form';
import { useAddTeamAgent } from '../primitives/add-team-agent';
import { createAgentInviteDraft } from '../primitives/agent-invite-draft';

/**
 * The Agent side of Invite to Team, wired to the computer catalog. Add waits
 * here until the agent is online, then closes into its DM, where it has
 * said hi. Past the wait it closes into the DM anyway, where the setup card
 * shows the agent starting.
 */
export function InviteAgentPanel(props: {
  teamId: string;
  onCancel: () => void;
  /** The agent was added; the dialog closes. */
  onInvited: () => void;
}) {
  const offer = useComputerOfferQuery(() => true);
  // What was typed before Update card took the admin to Billing.
  const draft = createAgentInviteDraft(props.teamId);
  const add = useAddTeamAgent({
    teamId: () => props.teamId,
    onAdded: ({ agent }) => {
      draft.forget();
      props.onInvited();
      fireAndForget(openAgentDirectMessage(agent.userId), 'team-agent.add');
    },
  });

  return (
    <InviteAgentForm
      offer={offer.isSuccess ? offer.data : undefined}
      offerUpdatedAt={offer.dataUpdatedAt}
      offerFailed={offer.isError}
      onRetryOffer={() => fireAndForget(offer.refetch(), 'team-agent.offer')}
      state={add.state()}
      purchaseKey={add.purchaseKey()}
      initialName={draft.initial?.name}
      onCancel={() => {
        draft.forget();
        props.onCancel();
      }}
      onSubmit={(request) => fireAndForget(add.add(request), 'team-agent.add')}
      onRetryStart={(agent) =>
        fireAndForget(add.retry(agent), 'team-agent.add')
      }
      onEdit={add.edit}
      onBilling={(name) => {
        draft.save(name);
        props.onCancel();
        openBilling();
      }}
    />
  );
}

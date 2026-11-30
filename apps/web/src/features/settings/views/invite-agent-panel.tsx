import { fireAndForget } from '@core/util/fireAndForget';
import { useComputerOffersQuery } from '@queries/computers/computers';
import {
  openAgentDirectMessage,
  openBilling,
} from '../../notifications/computer-setup-toast';
import { InviteAgentForm } from '../components/invite-agent-form';
import { useAddTeamAgent } from '../primitives/add-team-agent';
import { createAgentInviteDraft } from '../primitives/agent-invite-draft';

/**
 * The Agent side of Invite to Team, wired to the computer catalog. Add shows
 * the create's stages here until the agent is online, then closes into its
 * DM, where it has said hi. The dialog can close meanwhile: the create
 * carries on, its ready notice follows, and opening Invite Agent again
 * shows the same create.
 */
export function InviteAgentPanel(props: {
  teamId: string;
  onCancel: () => void;
  /** The agent was added; the dialog closes. */
  onInvited: () => void;
}) {
  const offers = useComputerOffersQuery(() => true);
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
  fireAndForget(add.resume(), 'team-agent.add');

  return (
    <InviteAgentForm
      offers={offers.isSuccess ? offers.data : undefined}
      offersFailed={offers.isError}
      onRetryOffers={() => fireAndForget(offers.refetch(), 'team-agent.offers')}
      state={add.state()}
      purchaseKey={add.purchaseKey()}
      initialName={add.restored?.name ?? draft.initial?.name}
      initialSize={add.restored?.size ?? draft.initial?.size}
      onCancel={() => {
        draft.forget();
        add.dismiss();
        props.onCancel();
      }}
      onSubmit={(request, size) =>
        fireAndForget(add.add(request, size), 'team-agent.add')
      }
      onRetryStart={(agent) =>
        fireAndForget(add.retry(agent), 'team-agent.add')
      }
      onOpenStarting={add.openStarting}
      onEdit={add.edit}
      onBilling={({ name, size }) => {
        draft.save(name, size);
        props.onCancel();
        openBilling();
      }}
    />
  );
}

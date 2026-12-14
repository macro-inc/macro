import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import TrashIcon from '@icon/system/regular/trash.svg';
import { useRemoveTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { TeamAgent } from '@service-auth/team-agents';
import { ConfirmDialog, Dropdown } from '@ui';

/** The agent teammate a removal names. */
export type RemovableTeamAgent = Pick<TeamAgent, 'teamId' | 'userId' | 'name'>;

/**
 * Remove agent, as an item in a ⋯ menu: Members' rows, the teammate
 * sidebar's head and the Agents sidebar's rows. Offer it to the team's
 * owners and admins only.
 */
export function RemoveTeamAgentMenuItem(props: { onSelect: () => void }) {
  return (
    <Dropdown.Item
      class="text-failure data-highlighted:text-failure data-highlighted:bg-failure-bg"
      onSelect={() => props.onSelect()}
    >
      <TrashIcon class="size-4" />
      {t('teamAgents.remove')}
    </Dropdown.Item>
  );
}

/**
 * The one confirmation before an agent teammate is removed, wherever Remove
 * agent is offered; open while `agent` is set. Removing deletes its computer,
 * mailbox and workspace and deactivates its account, so its DMs turn read
 * only. A failure keeps the dialog open and says so.
 */
export function RemoveTeamAgentDialog(props: {
  agent: RemovableTeamAgent | undefined;
  onClose: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveTeamAgentMutation();

  const confirm = () => {
    const agent = props.agent;
    if (!agent) return;

    remove.mutate(
      { teamId: agent.teamId, userId: agent.userId },
      {
        onSuccess: () => props.onClose(),
        onError: () =>
          toast.failure(t('teamAgents.removeFailed', { name: agent.name })),
      }
    );
  };

  return (
    <ConfirmDialog
      open={!!props.agent}
      onOpenChange={(open) => !open && props.onClose()}
      onCloseAutoFocus={props.onCloseAutoFocus}
      title={t('teamAgents.removeTitle', { name: props.agent?.name ?? '' })}
      tone="danger"
      confirmLabel={t('teamAgents.removeConfirm')}
      pending={remove.isPending}
      onConfirm={confirm}
      body={t('teamAgents.removeBody')}
    />
  );
}

import {
  type ChangePermissionsResult,
  declineReasonName,
  type ExecutionPermission,
  methodsTitle,
  PermissionProposal,
  ShowPermissionsNotice,
  type ShowPermissionsResult,
} from '@app/features/agent-permissions';
import { t } from '@app/lib/i18n';
import { useOptionalAgentSession } from '../context/AgentSessionContext';
import { ToolCard } from '../ui';

function useSessionNames() {
  const session = useOptionalAgentSession();
  return {
    agent: () => session?.bot()?.name ?? t('agentPermissionsChat.theAgent'),
    owner: () => {
      const ownerId = session?.session()?.ownerId;
      return ownerId
        ? (session?.displayName(ownerId) ?? ownerId)
        : t('agentPermissionsChat.theOwner');
    },
    /** The policy is the session owner's: only they apply changes to it. */
    isOwner: () => {
      const ownerId = session?.session()?.ownerId;
      return ownerId !== undefined && ownerId === session?.userId();
    },
  };
}

/** A ShowPermissions call, once answered: the agent's current permissions. */
export function ShowPermissionsPart(props: { result: ShowPermissionsResult }) {
  const names = useSessionNames();
  return <ShowPermissionsNotice agent={names.agent()} result={props.result} />;
}

/** A ChangePermissions call, once answered: a proposal for the owner. */
export function ChangePermissionsPart(props: {
  result: ChangePermissionsResult;
}) {
  const names = useSessionNames();
  return (
    <PermissionProposal
      agent={names.agent()}
      owner={names.owner()}
      canAnswer={names.isOwner()}
      result={props.result}
    />
  );
}

/**
 * A program that never ran because its hold was denied, cancelled or not
 * answered in time: one quiet row, since the hold's own row has the answer.
 */
export function DeclinedProgramLine(props: {
  permission: Extract<ExecutionPermission, { status: 'declined' }>;
}) {
  return (
    <div data-permission-declined={props.permission.reason}>
      <ToolCard
        title={methodsTitle(props.permission.methods)}
        status="completed"
        muted
        trailing={t('agentPermissionsChat.notRun', {
          reason: declineReasonName(props.permission.reason),
        })}
      />
    </div>
  );
}

import {
  currentAppPath,
  PermissionApprovalCard,
  parsePermissionHold,
  useAgentPermissionsFlag,
  useOpenAgentPermissions,
} from '@app/features/agent-permissions';
import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ToolApprovalAnswerDto } from '@service-agent-harness/generated/schemas';
import { createMemo, type JSX, Show } from 'solid-js';
import { useOptionalAgentSession } from '../context/AgentSessionContext';
import type { HeldToolApproval } from '../primitives/create-tool-approval-controller';

/**
 * A program held because SDK methods it calls are set to Ask (a `macro-sdk`
 * hold), above the composer: the approver answers, everyone else waits.
 */
export function PermissionApprovalRequest(props: {
  request: HeldToolApproval;
  /** Shown while the hold's arguments are missing or unreadable. */
  fallback: JSX.Element;
}) {
  const session = useOptionalAgentSession();
  const approvals = () => session?.toolApprovals;
  const flag = useAgentPermissionsFlag();
  const openPermissions = useOpenAgentPermissions();

  // A subagent's request carries its arguments. The session's own doesn't;
  // its transcript part does.
  const hold = createMemo(() => {
    if (props.request.arguments !== undefined) {
      return parsePermissionHold(props.request.arguments);
    }
    for (const message of session?.messages() ?? []) {
      for (const part of message.parts) {
        if (
          part.kind === 'tool_approval' &&
          part.approvalId === props.request.approvalId
        ) {
          return parsePermissionHold(part.arguments);
        }
      }
    }
    return undefined;
  });

  const agent = () =>
    session?.bot()?.name ?? t('agentPermissionsChat.theAgent');
  const agentId = () => session?.bot()?.id ?? session?.session()?.botId;
  const approver = () => {
    const ownerId = session?.session()?.ownerId;
    return ownerId
      ? (session?.displayName(ownerId) ?? ownerId)
      : t('agentPermissionsChat.theOwner');
  };
  const canApprove = () => approvals()?.canApprove(props.request) === true;
  const answer = (value: ToolApprovalAnswerDto) =>
    fireAndForget(
      approvals()?.answer(props.request.approvalId, value),
      'agent-interactions'
    );
  const editPermissions = () => {
    const id = agentId();
    if (!flag() || !id) return undefined;
    return () => openPermissions(id, { returnTo: currentAppPath() });
  };

  return (
    <Show when={hold()} fallback={props.fallback}>
      {(current) => (
        <PermissionApprovalCard
          agent={agent()}
          approver={approver()}
          canApprove={canApprove()}
          canCancel={approvals()?.canCancel() === true}
          methods={current().methods}
          sdk={current().sdk}
          module={current().module}
          subagent={props.request.subagent?.title}
          disabled={approvals()?.answering(props.request.approvalId)}
          onDeny={() => answer('deny')}
          onAllowOnce={() => answer('approve')}
          onAllowInSession={() => answer('approve_and_remember')}
          onCancel={() => answer('cancel')}
          onEditPermissions={editPermissions()}
        />
      )}
    </Show>
  );
}

import { PERMISSION_HOLD_SLUG } from '@app/features/agent-permissions/queries/wire';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ToolApprovalAnswerDto } from '@service-agent-harness/generated/schemas';
import { Show } from 'solid-js';
import { useOptionalAgentSession } from '../context/AgentSessionContext';
import type { HeldToolApproval } from '../primitives/create-tool-approval-controller';
import {
  describeStandingApproval,
  describeToolCall,
  possessive,
} from '../state/tool-approval-wording';
import { ToolApprovalCard } from '../ui/ToolApprovalCard';
import { PermissionApprovalRequest } from './PermissionApprovalRequest';

/**
 * A held tool call above the composer, said as what the agent wants to do. A
 * hold on the agent's permissions (`macro-sdk`) gets its own card.
 */
export function ToolApprovalRequest(props: { request: HeldToolApproval }) {
  return (
    <Show
      when={props.request.serverSlug === PERMISSION_HOLD_SLUG}
      fallback={<HeldToolCallRequest request={props.request} />}
    >
      <PermissionApprovalRequest
        request={props.request}
        fallback={<HeldToolCallRequest request={props.request} />}
      />
    </Show>
  );
}

function HeldToolCallRequest(props: { request: HeldToolApproval }) {
  const session = useOptionalAgentSession();
  const name = (userId: string | null | undefined) =>
    userId ? (session?.displayName(userId) ?? userId) : undefined;
  const approvals = () => session?.toolApprovals;
  const owner = () => name(session?.session()?.ownerId) ?? 'the session owner';
  const server = () => ({
    slug: props.request.serverSlug,
    name: props.request.serverName,
  });
  const whose = () =>
    approvals()?.canApprove(props.request) ? 'your' : possessive(owner());
  const action = () =>
    describeToolCall(server(), props.request.toolName, whose());
  // Only a person can be remembered, not a bot acting on nobody's behalf.
  const standing = () =>
    props.request.requestedBy
      ? describeStandingApproval(server(), props.request.toolName, whose())
      : undefined;
  const answer = (value: ToolApprovalAnswerDto) =>
    fireAndForget(
      approvals()?.answer(props.request.approvalId, value),
      'agent-interactions'
    );
  return (
    <ToolApprovalCard
      action={action()}
      standing={standing()}
      requester={name(props.request.requestedBy)}
      ownTurn={
        !!props.request.requestedBy &&
        props.request.requestedBy === session?.session()?.ownerId
      }
      owner={owner()}
      subagent={props.request.subagent?.title}
      canApprove={approvals()?.canApprove(props.request) === true}
      canCancel={approvals()?.canCancel() === true}
      disabled={approvals()?.answering(props.request.approvalId)}
      onApprove={() => answer('approve')}
      onApproveAlways={() => answer('approve_and_remember')}
      onDeny={() => answer('deny')}
      onCancel={() => answer('cancel')}
    />
  );
}

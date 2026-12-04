/**
 * A tool call held for the session owner, once answered. Pending ones live
 * above the composer so there is only one place to answer them.
 */

import {
  methodsTitle,
  PERMISSION_HOLD_SLUG,
  type PermissionHold,
  parsePermissionHold,
  WhatWillRun,
} from '@app/features/agent-permissions';
import { t } from '@app/lib/i18n';
import type {
  MessagePart,
  ToolApprovalStatus,
} from '@service-agent-fold/generated/types';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import { useOptionalAgentSession } from '../../context/AgentSessionContext';
import {
  describeToolCall,
  possessive,
} from '../../state/tool-approval-wording';
import { ToolCard } from '../../ui';

export function ToolApprovalPart(props: {
  part: Extract<MessagePart, { kind: 'tool_approval' }>;
}) {
  const session = useOptionalAgentSession();
  const by = () => {
    const resolvedBy = props.part.resolvedBy;
    return resolvedBy
      ? (session?.displayName(resolvedBy) ?? resolvedBy)
      : undefined;
  };
  const owner = () => {
    const ownerId = session?.session()?.ownerId;
    if (!ownerId) return "the owner's";
    return ownerId === session?.userId()
      ? 'your'
      : possessive(session?.displayName(ownerId) ?? ownerId);
  };
  // "Read your email", from "read your email".
  const title = () => {
    const action = describeToolCall(
      { slug: props.part.serverSlug, name: props.part.serverName },
      props.part.toolName,
      owner()
    );
    return action.charAt(0).toUpperCase() + action.slice(1);
  };
  const outcome = () =>
    match(props.part.status)
      .with('pending', () => 'Waiting for approval')
      .with('approved', () => {
        const approved = props.part.remembered ? 'Always allowed' : 'Approved';
        return by() ? `${approved} by ${by()}` : approved;
      })
      .with('denied', () => (by() ? `Declined by ${by()}` : 'Declined'))
      .with('cancelled', () => (by() ? `Cancelled by ${by()}` : 'Cancelled'))
      .with('expired', () => 'Not approved in time')
      .exhaustive();

  const hold = () =>
    props.part.serverSlug === PERMISSION_HOLD_SLUG
      ? parsePermissionHold(props.part.arguments)
      : undefined;

  return (
    <Show when={props.part.status !== 'pending'}>
      <Show
        when={hold()}
        fallback={
          <ToolCard
            title={title()}
            trailing={<span class="text-ink">{outcome()}</span>}
            status="completed"
          />
        }
      >
        {(current) => (
          <PermissionHoldOutcome
            hold={current()}
            status={props.part.status}
            remembered={props.part.remembered}
          />
        )}
      </Show>
    </Show>
  );
}

/**
 * How a hold on the agent's permissions ended, as its row: what it asked for
 * and the answer ("Send email · Denied"), with what it would run inside.
 */
function PermissionHoldOutcome(props: {
  hold: PermissionHold;
  status: ToolApprovalStatus;
  remembered: boolean;
}) {
  const outcome = () =>
    match(props.status)
      .with('pending', () => '')
      .with('approved', () =>
        props.remembered
          ? t('agentPermissionsChat.allowedInSession')
          : t('agentPermissionsChat.allowedOnce')
      )
      .with('denied', () => t('agentPermissionsChat.denied'))
      .with('cancelled', () => t('agentPermissionsChat.cancelled'))
      .with('expired', () => t('agentPermissionsChat.notApprovedInTime'))
      .exhaustive();
  return (
    <div data-permission-outcome={props.status}>
      <ToolCard
        title={methodsTitle(props.hold.methods)}
        trailing={
          <span
            classList={{
              'text-failure': props.status === 'denied',
              'text-ink': props.status !== 'denied',
            }}
          >
            {outcome()}
          </span>
        }
        status="completed"
      >
        <WhatWillRun
          methods={props.hold.methods}
          sdk={props.hold.sdk}
          module={props.hold.module}
        />
      </ToolCard>
    </div>
  );
}

import { useUserId } from '@core/context/user';
import {
  getDisplayName,
  getDisplayNameParts,
  macroIdToEmail,
  tryMacroId,
} from '@core/user';
import {
  useChannelAccessRequestQuery,
  useResolveChannelAccessRequestMutation,
} from '@queries/channel/access-requests';
import { useChannelParticipantsQuery } from '@queries/channel/channel-participants';
import { getBotDisplayName } from '@queries/messages/message-sender';
import type { ChannelAccessDecision } from '@service-storage/generated/schemas/channelAccessDecision';
import { Match, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { AgentRequestActivity } from '../agent-requests/agent-request';
import {
  AccessRequestActivityRow,
  type AccessRequestOutcome,
} from './components/AccessRequestActivityRow';
import { SystemActivityRow } from './components/SystemActivityRow';
import {
  requesterLabel,
  type SystemActivity as SystemActivityEvent,
} from './core/system-activity';

function name(id: string | null | undefined): string {
  if (!id) return 'Someone';
  return getBotDisplayName(id) || getDisplayName(tryMacroId(id)) || 'Someone';
}

function requesterName(id: string, stored: string | undefined): string {
  return requesterLabel(getDisplayNameParts(tryMacroId(id)), stored, name(id));
}

/** App composition uses the same cached principal names as channel messages. */
export function SystemActivity(props: {
  channelId: string;
  event: SystemActivityEvent;
}) {
  const participant = () =>
    match(props.event.action)
      .with({ kind: 'participant_added' }, ({ participants }) =>
        participants.map(name).join(', ')
      )
      .with({ kind: 'participant_removed' }, ({ participant }) =>
        name(participant)
      )
      .with(
        { kind: 'renamed' },
        { kind: 'picture_changed' },
        { kind: 'call_ended' },
        { kind: 'unknown' },
        { kind: 'access_requested' },
        { kind: 'agent_requested' },
        () => 'a participant'
      )
      .exhaustive();
  const accessRequest = () =>
    props.event.action.kind === 'access_requested'
      ? props.event.action
      : undefined;
  const agentRequest = () =>
    props.event.action.kind === 'agent_requested'
      ? props.event.action.request
      : undefined;
  return (
    <Switch
      fallback={
        <SystemActivityRow
          event={props.event}
          actorName={name(props.event.actorId)}
          participantName={participant()}
        />
      }
    >
      <Match when={accessRequest()}>
        {(request) => (
          <AccessRequestActivity
            channelId={props.channelId}
            requestId={request().requestId}
            requesterName={request().requesterName}
            event={props.event}
          />
        )}
      </Match>
      <Match when={agentRequest()}>
        {(request) => (
          <AgentRequestActivity eventId={props.event.id} request={request()} />
        )}
      </Match>
    </Switch>
  );
}

/** Participants answer a request to join from its timeline entry. */
function AccessRequestActivity(props: {
  channelId: string;
  requestId: string;
  requesterName: string | undefined;
  event: SystemActivityEvent;
}) {
  const userId = useUserId();
  const request = useChannelAccessRequestQuery(
    () => props.channelId,
    () => props.requestId
  );
  const participants = useChannelParticipantsQuery(() => props.channelId);
  const resolve = useResolveChannelAccessRequestMutation();
  const requesterEmail = () => {
    const id = tryMacroId(props.event.actorId);
    return id ? macroIdToEmail(id) : undefined;
  };
  const isParticipant = () =>
    !participants.isPending &&
    (participants.data ?? []).some(
      (participant) => participant.user_id === userId()
    );
  const outcome = (): AccessRequestOutcome => {
    if (request.isPending) return { kind: 'loading' };
    const current = request.data;
    if (!current) return { kind: 'unavailable' };
    return match(current.status)
      .returnType<AccessRequestOutcome>()
      .with('pending', () => ({
        kind: 'pending',
        canAnswer: isParticipant(),
      }))
      .with('approved', () => ({ kind: 'approved' }))
      .with('denied', () => ({ kind: 'denied', by: name(current.resolved_by) }))
      .with('cancelled', () => ({ kind: 'withdrawn' }))
      .exhaustive(() => ({ kind: 'unavailable' }));
  };
  const answer = (decision: ChannelAccessDecision) =>
    resolve.mutate({
      channelId: props.channelId,
      requestId: props.requestId,
      decision,
    });
  return (
    <AccessRequestActivityRow
      eventId={props.event.id}
      occurredAt={props.event.occurredAt}
      requesterName={requesterName(props.event.actorId, props.requesterName)}
      requesterEmail={requesterEmail()}
      outcome={outcome()}
      busy={resolve.isPending}
      onApprove={() => answer('approve')}
      onDeny={() => answer('deny')}
    />
  );
}

import { match } from 'ts-pattern';
import type { AgentRequestEvent } from '../../agent-requests/core/request';

export type SystemActivity = {
  id: string;
  actorId: string;
  occurredAt: string;
  action:
    | { kind: 'renamed'; name?: string }
    | { kind: 'picture_changed' }
    /** Several when consecutive additions by one actor share a row. */
    | { kind: 'participant_added'; participants: string[] }
    | { kind: 'participant_removed'; participant: string }
    | { kind: 'call_ended'; durationMs: number }
    /** `requesterName` is their profile name when they asked; older events lack it. */
    | { kind: 'access_requested'; requestId: string; requesterName?: string }
    /** An agent asked people here for something, answered on its own card. */
    | { kind: 'agent_requested'; request: AgentRequestEvent }
    | { kind: 'unknown' };
};

/** Like a mention: the requester's current name once it has loaded, else the
 * name stored with the event, so the entry mounts at its final height. Older
 * events have none and use `fallback` (the email until names load). */
export function requesterLabel(
  current: { firstName: string; lastName: string; fullName: string },
  stored: string | undefined,
  fallback: string
): string {
  if (current.firstName || current.lastName) return current.fullName;
  return stored || fallback;
}

export function callDuration(durationMs: number): string {
  const seconds = Math.max(0, Math.floor(durationMs / 1000));
  if (seconds < 60) return `${seconds} ${seconds === 1 ? 'second' : 'seconds'}`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} ${minutes === 1 ? 'minute' : 'minutes'}`;
  const hours = Math.floor(minutes / 60);
  const remainder = minutes % 60;
  return `${hours} ${hours === 1 ? 'hour' : 'hours'}${remainder ? ` ${remainder} ${remainder === 1 ? 'minute' : 'minutes'}` : ''}`;
}

/** Whether the actor added themselves: joined rather than added someone. */
export function isSelfJoin(event: SystemActivity): boolean {
  return (
    event.action.kind === 'participant_added' &&
    event.action.participants.length === 1 &&
    event.action.participants[0] === event.actorId
  );
}

/** `participantName` names every participant, comma separated. */
export function systemActivityDescription(
  event: SystemActivity,
  participantName: string
): { verb: string; subject?: string } {
  return match(event.action)
    .with({ kind: 'renamed' }, ({ name }) =>
      name
        ? { verb: 'renamed the channel to', subject: name }
        : { verb: 'renamed the channel' }
    )
    .with({ kind: 'picture_changed' }, () => ({
      verb: 'updated the channel profile picture',
    }))
    .with({ kind: 'participant_added' }, () =>
      isSelfJoin(event)
        ? { verb: 'joined the channel' }
        : { verb: 'added', subject: participantName }
    )
    .with({ kind: 'participant_removed' }, ({ participant }) =>
      participant === event.actorId
        ? { verb: 'left the channel' }
        : { verb: 'removed', subject: participantName }
    )
    .with({ kind: 'call_ended' }, ({ durationMs }) => ({
      verb: `started a call that lasted ${callDuration(durationMs)}`,
    }))
    .with({ kind: 'access_requested' }, () => ({
      verb: 'asked to join the channel',
    }))
    .with({ kind: 'agent_requested' }, () => ({
      verb: 'asked for a credential',
    }))
    .with({ kind: 'unknown' }, () => ({ verb: 'updated the channel' }))
    .exhaustive();
}

export function describeSystemActivity(
  event: SystemActivity,
  participantName: string
): string {
  const { verb, subject } = systemActivityDescription(event, participantName);
  return subject ? `${verb} ${subject}` : verb;
}

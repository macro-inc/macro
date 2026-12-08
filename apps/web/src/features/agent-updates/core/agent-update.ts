import type { AgentSessionEntity } from '@entity';
import type {
  FoldedMessage,
  PendingInteraction,
} from '@service-agent-fold/generated/types';
import { isSessionArchived } from '@service-agent-harness/session-archive';
import type { AgentUpdate as ListedAgentUpdate } from '@service-cognition/generated/tools/types';
import { match } from 'ts-pattern';
import {
  isCoderHarness,
  systemBotKind,
} from '../../agents-view/core/agent-kind';

export type AgentUpdate = {
  id: string;
  sessionId: string;
  sessionName: string;
  updatedAt: number;
  summary: string;
} & (
  | { kind: 'stalled' }
  | { kind: 'interaction'; request: PendingInteraction }
);

export type UpdateSession = Pick<
  AgentSessionEntity,
  | 'id'
  | 'name'
  | 'ownerId'
  | 'archivedBy'
  | 'harness'
  | 'botId'
  | 'turnState'
  | 'updatedAt'
>;

/** The fields of a listed agent update that open its session's cards. */
export type UpdateItem = Pick<
  ListedAgentUpdate,
  'sessionId' | 'sessionName' | 'harness' | 'kind' | 'since'
>;

/**
 * One entry per session in a ListAgentUpdates result or an `agentUpdates`
 * view. Waiting sessions are opened live, so their cards show the current
 * request and leave once it is answered.
 */
export function sessionsOf(
  updates: { items: readonly UpdateItem[] },
  ownerId: string | undefined
): UpdateSession[] {
  if (!ownerId) return [];
  const sessions = new Map<string, UpdateSession>();
  for (const item of updates.items) {
    if (sessions.has(item.sessionId)) continue;
    sessions.set(item.sessionId, {
      id: item.sessionId,
      name: item.sessionName,
      ownerId,
      archivedBy: null,
      harness: item.harness,
      botId: '',
      turnState: item.kind === 'stalled' ? 'running' : 'blocked',
      updatedAt: item.since,
    });
  }
  return [...sessions.values()];
}

export function eligibleSessions(
  sessions: readonly UpdateSession[],
  ownerId: string | undefined
): UpdateSession[] {
  if (!ownerId) return [];
  return sessions.filter(
    (session) =>
      session.ownerId === ownerId &&
      !isSessionArchived(session) &&
      (isCoderHarness(session.harness) ||
        (!session.harness && systemBotKind(session.botId) === 'coder'))
  );
}

export function blockedSessions(
  sessions: readonly UpdateSession[]
): UpdateSession[] {
  return sessions.filter((session) => session.turnState === 'blocked');
}

function timestamp(session: UpdateSession): number {
  const value = session.updatedAt ? new Date(session.updatedAt).getTime() : 0;
  return Number.isFinite(value) ? value : 0;
}

function summary(
  request: PendingInteraction,
  messages: readonly FoldedMessage[]
): string {
  return match(request)
    .with({ kind: 'permission' }, (permission) => {
      const tool = messages
        .find(
          (message) =>
            message.author.kind === 'agent' && message.turn === permission.turn
        )
        ?.parts.find(
          (part) => part.kind === 'tool_use' && part.id === permission.toolCall
        );
      if (tool?.kind !== 'tool_use') return 'Wants permission to run a tool';
      const label =
        tool.detail.kind === 'terminal'
          ? (tool.detail.command ?? 'a command')
          : tool.name.kind === 'mcp'
            ? tool.name.tool
            : tool.name.name;
      return `Wants to run ${label.replace(/\s+/g, ' ')}`;
    })
    .with({ kind: 'elicitation' }, () => 'Has a question')
    .with(
      { kind: 'tool_approval' },
      (approval) =>
        `Wants to use ${approval.toolName} from ${approval.serverName}`
    )
    .exhaustive();
}

/** A running session counts as stalled after this long without activity. */
const STALL_MS = 20 * 60_000;

/**
 * Last activity of each session the server reports as stalled. The server
 * reads the session's newest log entry; the session row's `updatedAt` is not
 * bumped while an agent streams, so it can't tell a stall on its own.
 */
export function stalledSinceOf(updates: {
  items: readonly Pick<UpdateItem, 'sessionId' | 'kind' | 'since'>[];
}): Map<string, number> {
  const stalled = new Map<string, number>();
  for (const item of updates.items) {
    if (item.kind !== 'stalled') continue;
    const since = new Date(item.since).getTime();
    if (Number.isFinite(since)) stalled.set(item.sessionId, since);
  }
  return stalled;
}

export function selectAgentUpdates(
  sessions: readonly UpdateSession[],
  pendingBySession: ReadonlyMap<string, readonly PendingInteraction[]>,
  messagesBySession: ReadonlyMap<string, readonly FoldedMessage[]>,
  stalledSince: ReadonlyMap<string, number>,
  now = Date.now()
): AgentUpdate[] {
  return sessions
    .flatMap((session): AgentUpdate[] => {
      const updatedAt = timestamp(session);
      const sessionName = session.name || 'Untitled conversation';
      if (session.turnState === 'running') {
        const since = stalledSince.get(session.id);
        if (since === undefined) return [];
        // A later change to the session itself outdates the server's report.
        const lastActivity = Math.max(since, updatedAt);
        if (now - lastActivity <= STALL_MS) return [];
        return [
          {
            kind: 'stalled',
            // A new stall after fresh activity is a new update, even once
            // an earlier one was dismissed.
            id: `${session.id}:stalled:${lastActivity}`,
            sessionId: session.id,
            sessionName,
            updatedAt: lastActivity,
            summary: `No activity for ${Math.floor((now - lastActivity) / 60_000)} minutes`,
          },
        ];
      }
      if (session.turnState !== 'blocked') return [];
      return (pendingBySession.get(session.id) ?? []).toReversed().map(
        (request): AgentUpdate => ({
          kind: 'interaction',
          id: `${session.id}:${request.turn}:${request.kind}:${request.kind === 'tool_approval' ? request.approvalId : request.requestId}`,
          sessionId: session.id,
          sessionName,
          updatedAt,
          summary: summary(request, messagesBySession.get(session.id) ?? []),
          request,
        })
      );
    })
    .toSorted((left, right) => right.updatedAt - left.updatedAt);
}

/**
 * What "Chat about this" asks the assistant, after a mention of the session:
 * a complete request the user can send as is or edit.
 */
export function chatAboutPrompt(update: AgentUpdate): string {
  return update.kind === 'stalled'
    ? `${update.summary.replace(/^No/, 'has had no')}. Check what it is doing and whether it is stuck.`
    : `is waiting on me (${update.summary.charAt(0).toLowerCase()}${update.summary.slice(1)}). Help me decide how to answer.`;
}

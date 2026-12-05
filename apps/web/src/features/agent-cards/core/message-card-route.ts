import { isGithubPullRequestUrl } from '@macro-inc/lexical-core';
import { match, P } from 'ts-pattern';

/** What an `<m-document-card>` names: its block, its id and its params. */
export type MessageCardSource = {
  blockName: string;
  documentId: string;
  blockParams?: Record<string, string>;
};

/**
 * The card a message draws for an `<m-document-card>`, by its `blockName`.
 * `document` keeps today's document card; `task` keeps today's task card.
 */
export type MessageCardRoute =
  | { kind: 'event'; eventId: string; occurrenceKey?: string }
  | { kind: 'routine'; routineId: string }
  | { kind: 'agent-session'; sessionId: string }
  | { kind: 'pull-request'; url: string }
  | { kind: 'task'; taskId: string }
  | { kind: 'email-thread'; threadId: string }
  /** No snapshot id: the card can only say where the mail came from. */
  | { kind: 'agent-mail'; snapshotId: string | undefined }
  | { kind: 'document' };

/** A non-empty param, or undefined. */
function param(
  params: Record<string, string> | undefined,
  name: string
): string | undefined {
  const value = params?.[name]?.trim();
  return value ? value : undefined;
}

/**
 * Routes a card in a message to the card that draws it. A pull request card
 * whose URL is not a GitHub pull request, like any unknown block, falls back
 * to the document card.
 */
export function messageCardRoute(source: MessageCardSource): MessageCardRoute {
  return match(source.blockName)
    .returnType<MessageCardRoute>()
    .with('calendar', () => ({
      kind: 'event',
      eventId: source.documentId,
      occurrenceKey: param(source.blockParams, 'occurrenceKey'),
    }))
    .with('routine', () => ({ kind: 'routine', routineId: source.documentId }))
    .with('agent', () => ({
      kind: 'agent-session',
      sessionId: source.documentId,
    }))
    .with('pr', () => {
      const url = param(source.blockParams, 'url') ?? source.documentId;
      return isGithubPullRequestUrl(url)
        ? { kind: 'pull-request', url }
        : { kind: 'document' };
    })
    .with('task', () => ({ kind: 'task', taskId: source.documentId }))
    .with('email', () => ({
      kind: 'email-thread',
      threadId: source.documentId,
    }))
    .with('agent-mail', () => ({
      kind: 'agent-mail',
      snapshotId: param(source.blockParams, 'snapshotId'),
    }))
    .with(P.string, () => ({ kind: 'document' }))
    .exhaustive();
}

/**
 * Whether a message draws this card from the agent cards kit rather than as
 * today's document card or mention.
 */
export function isEntityMessageCard(route: MessageCardRoute): boolean {
  return route.kind !== 'document';
}

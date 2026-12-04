import type { ConversationState } from './conversation-state';

export type SessionStatus =
  | 'idle'
  | 'working'
  | 'waiting'
  | 'unread'
  | 'failed';

/**
 * Rows under Waiting on you use an unread mark, since the section heading
 * carries the waiting state; a waiting row anywhere else shows the waiting
 * glyph itself.
 */
export function sessionRowStatus(
  state: ConversationState,
  failed: boolean,
  unread: boolean,
  waiting: boolean
): SessionStatus {
  if (waiting) return 'unread';
  if (state === 'waiting') return 'waiting';
  if (state === 'working' || state === 'starting') return 'working';
  if (failed) return 'failed';
  if (unread) return 'unread';
  return 'idle';
}

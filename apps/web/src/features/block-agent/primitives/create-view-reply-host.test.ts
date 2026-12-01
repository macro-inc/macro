import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import { answerAfter } from './create-view-reply-host';

function message(
  turn: number,
  author: FoldedMessage['author'],
  text: string
): FoldedMessage {
  return {
    agentSessionId: 's',
    key: `${turn}:${author.kind}`,
    turn,
    author,
    requestId: null,
    parts: [{ kind: 'text', text }],
    stop: null,
    pending: false,
    segments: [],
  } as unknown as FoldedMessage;
}

describe('answerAfter', () => {
  it('is the first prompt after the turn that showed the view', () => {
    const messages = [
      message(0, { kind: 'user', userId: null }, 'Plan the launch'),
      message(0, { kind: 'agent' }, 'Which date?'),
      message(1, { kind: 'user', userId: null }, 'Plan for January 21.'),
      message(2, { kind: 'user', userId: null }, 'Thanks'),
    ];
    expect(answerAfter(messages, 0)).toBe('Plan for January 21.');
    expect(answerAfter(messages, 2)).toBeUndefined();
  });
});

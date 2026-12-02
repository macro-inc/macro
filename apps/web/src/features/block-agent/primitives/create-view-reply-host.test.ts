import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { err, ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import type { AgentSessionState } from '../context/AgentSessionContext';
import { answerAfter, createViewReplyHost } from './create-view-reply-host';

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

describe('createViewReplyHost', () => {
  function session(
    turn: string,
    issued: () => Promise<unknown> | undefined
  ): AgentSessionState {
    return {
      sessionId: () => 's',
      session: () => ({ canEdit: true }),
      turn: () => turn,
      messages: () => [],
      issue: vi.fn(issued),
    } as unknown as AgentSessionState;
  }

  it('waits while the agent is mid-turn', async () => {
    const busy = session('running', () => Promise.resolve(ok({})));
    const host = createViewReplyHost(busy, () => 0);
    expect(host.canReply()).toBe(false);
    expect(await host.send('Go')).toBe('refused');
    expect(busy.issue).not.toHaveBeenCalled();
  });

  it('sends a pick as a prompt from a view choice', async () => {
    const idle = session('idle', () => Promise.resolve(ok({})));
    const host = createViewReplyHost(idle, () => 0);
    expect(await host.send('Go')).toBe('sent');
    expect(idle.issue).toHaveBeenCalledWith(
      { type: 'prompt', prompt: 'Go' },
      { submitSurface: 'view_choice' }
    );
  });

  it('tells a refusal from a request that never answered', async () => {
    const refused = session('idle', () => Promise.resolve(err([])));
    expect(await createViewReplyHost(refused, () => 0).send('Go')).toBe(
      'refused'
    );
    const lost = session('idle', () => Promise.reject(new Error('timeout')));
    expect(await createViewReplyHost(lost, () => 0).send('Go')).toBe('unknown');
  });
});

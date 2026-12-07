import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import { isLiveTurn, liveTurnMessage } from './live-turn';
import { thoughtIsStreaming } from './thought-streaming';

const agent = (turn: number, stop: FoldedMessage['stop']): FoldedMessage => ({
  agentSessionId: 'session',
  key: `${turn}:agent`,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
  requestId: null,
  turn,
  author: { kind: 'agent' },
  parts: [{ kind: 'thought', text: 'hm' }],
  stop,
});
const user = (turn: number): FoldedMessage => ({
  agentSessionId: 'session',
  key: `${turn}:user`,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
  requestId: null,
  turn,
  author: { kind: 'user', userId: 'u' },
  parts: [{ kind: 'text', text: 'do it' }],
  stop: null,
});
const control = (turn: number): FoldedMessage => ({
  agentSessionId: 'session',
  key: `${turn}:user`,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
  requestId: 'r',
  turn,
  author: { kind: 'user', userId: 'u' },
  parts: [
    {
      kind: 'control',
      control: { kind: 'set_model', model: 'x' },
      outcome: { kind: 'accepted' },
    },
  ],
  stop: null,
});

describe('liveTurnMessage', () => {
  it('names the newest agent message while the session is working', () => {
    const tail = agent(1, null);
    expect(
      liveTurnMessage([user(0), agent(0, null), user(1), tail], true)
    ).toBe(tail);
  });

  it('names nothing once the session has stopped working, whatever stop says', () => {
    // A superseded turn keeps `stop: null`; a dead runtime never stamps one.
    expect(liveTurnMessage([user(0), agent(0, null)], false)).toBeUndefined();
  });

  it('names nothing while a prompt is still awaiting its reply', () => {
    expect(
      liveTurnMessage([user(0), agent(0, { kind: 'end_turn' }), user(1)], true)
    ).toBeUndefined();
  });

  it('does not keep a turn live across a trailing model change', () => {
    expect(
      liveTurnMessage([user(0), agent(0, null), control(1)], true)
    ).toBeUndefined();
  });

  it('names the agent message that follows a model change', () => {
    const next = agent(2, null);
    expect(
      liveTurnMessage([user(0), agent(0, null), control(1), next], true)
    ).toBe(next);
  });

  it('is empty for an empty transcript', () => {
    expect(liveTurnMessage([], true)).toBeUndefined();
  });
});

describe('isLiveTurn', () => {
  it('matches by turn and author, not identity', () => {
    const live = agent(3, null);
    expect(isLiveTurn({ ...live }, live)).toBe(true);
    expect(isLiveTurn(agent(2, null), live)).toBe(false);
    expect(isLiveTurn(user(3), live)).toBe(false);
  });

  it('is false when nothing is live', () => {
    expect(isLiveTurn(agent(0, null), undefined)).toBe(false);
  });
});

describe('thoughtIsStreaming', () => {
  it('is true only for the last part of an open turn', () => {
    expect(thoughtIsStreaming(true, 2, 3)).toBe(true);
    expect(thoughtIsStreaming(true, 0, 1)).toBe(true);
  });

  it('settles earlier thoughts while the turn is still running', () => {
    expect(thoughtIsStreaming(true, 0, 3)).toBe(false);
    expect(thoughtIsStreaming(true, 1, 3)).toBe(false);
  });

  it('settles every thought once the turn has a stop reason', () => {
    expect(thoughtIsStreaming(false, 0, 1)).toBe(false);
    expect(thoughtIsStreaming(false, 2, 3)).toBe(false);
  });

  it('is false for an empty parts list', () => {
    expect(thoughtIsStreaming(true, 0, 0)).toBe(false);
  });
});

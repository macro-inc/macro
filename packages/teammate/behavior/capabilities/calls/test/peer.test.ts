import { expect, test } from 'bun:test';
import {
  collide,
  decodeTurn,
  encodeTurn,
  isAgent,
  mostTurnChars,
  peerTurns,
  turnTimes,
} from '../peer.ts';

test('a turn goes over the data channel and back; anything else is not a turn', () => {
  expect(decodeTurn(encodeTurn('Sure, Thursday works.', false))).toEqual({
    v: 1,
    type: 'end',
    text: 'Sure, Thursday works.',
  });
  expect(decodeTurn(encodeTurn('Bye.', true))).toEqual({
    v: 1,
    type: 'end',
    text: 'Bye.',
    done: true,
  });
  expect(
    decodeTurn(encodeTurn('x'.repeat(mostTurnChars + 10), false))?.text
  ).toHaveLength(mostTurnChars);
  expect(decodeTurn(new TextEncoder().encode('not json'))).toBeUndefined();
  expect(
    decodeTurn(new TextEncoder().encode('{"v":2,"type":"end","text":"x"}'))
  ).toBeUndefined();
});

test("only Macro's agent attribute makes someone an agent", () => {
  expect(isAgent({ 'macro.program': 'agent' })).toBe(true);
  expect(isAgent({ 'macro.program': 'api_key' })).toBe(false);
  expect(isAgent({})).toBe(false);
  expect(isAgent(undefined)).toBe(false);
});

test('turns go by data only when everyone else is an agent that has sent one', () => {
  const tod = { identity: 'macro|tod', agent: true };
  const ann = { identity: 'macro|ann', agent: false };
  expect(peerTurns([tod], new Set(['macro|tod']))).toBe(true);
  expect(peerTurns([tod], new Set())).toBe(false);
  expect(peerTurns([tod, ann], new Set(['macro|tod']))).toBe(false);
  expect(peerTurns([], new Set())).toBe(false);
});

test('when two agents collide, exactly one answers', () => {
  const [low, high] = ['macro|a', 'macro|b'];
  expect(collide(low, high, false)).toBe('answer');
  expect(collide(high, low, false)).toBe('answer');
  const answers = [collide(low, high, true), collide(high, low, true)].filter(
    (step) => step !== 'keep'
  );
  expect(answers).toEqual(['yield']);
});

test("LiveKit's seconds become a turn's milliseconds", () => {
  expect(
    turnTimes(
      { transcriptionDelay: 1.0024, endOfTurnDelay: 1.0034 },
      { llmNodeTtft: 0.7386, ttsNodeTtfb: 0.2108, e2eLatency: 2.1124 }
    )
  ).toEqual({
    e2e: 2112,
    transcription: 1002,
    endOfTurn: 1003,
    ttft: 739,
    ttsTtfb: 211,
  });
  expect(turnTimes(undefined, undefined)).toEqual({
    e2e: undefined,
    transcription: undefined,
    endOfTurn: undefined,
    ttft: undefined,
    ttsTtfb: undefined,
  });
});

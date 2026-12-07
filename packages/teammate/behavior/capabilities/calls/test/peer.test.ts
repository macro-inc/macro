import { expect, test } from 'bun:test';
import {
  answerNext,
  collide,
  decodeTurn,
  encodeEnd,
  encodeText,
  heldUntil,
  isAgent,
  mostTurnChars,
  onText,
  peerTurns,
  talking,
  turnTimes,
} from '../peer.ts';

test("a reply's text and its end go over the data channel and back; anything else is not a turn", () => {
  expect(
    decodeTurn(
      encodeText({ n: 3, heard: 2, text: 'Sure, Thursday works.', done: false })
    )
  ).toEqual({
    v: 2,
    type: 'text',
    n: 3,
    heard: 2,
    text: 'Sure, Thursday works.',
  });
  expect(
    decodeTurn(encodeText({ n: 4, heard: 3, text: 'Bye.', done: true }))
  ).toEqual({
    v: 2,
    type: 'text',
    n: 4,
    heard: 3,
    text: 'Bye.',
    done: true,
  });
  expect(decodeTurn(encodeEnd(4, true))).toEqual({
    v: 2,
    type: 'end',
    n: 4,
    done: true,
  });
  expect(decodeTurn(encodeEnd(3, false))).toEqual({ v: 2, type: 'end', n: 3 });
  const long = decodeTurn(
    encodeText({
      n: 1,
      heard: 0,
      text: 'x'.repeat(mostTurnChars + 10),
      done: false,
    })
  );
  expect(long?.type === 'text' ? long.text : '').toHaveLength(mostTurnChars);
  expect(decodeTurn(new TextEncoder().encode('not json'))).toBeUndefined();
  // The turn that only said its end, after playing, is gone: both sides run one runtime.
  expect(
    decodeTurn(new TextEncoder().encode('{"v":1,"type":"end","text":"x"}'))
  ).toBeUndefined();
});

test('an agent thinks of its answer while the other still speaks, and answers what it is playing once it has played', () => {
  const [tod, timmy] = ['macro|tod', 'macro|timmy'];
  const idle = { sent: 2, thinking: false, speaking: false };
  // Timmy is quiet and Tod's text has Timmy's latest: answer now, audio held for Tod's end.
  expect(
    onText(timmy, tod, { heard: 2, text: 'Can you take Thursday?' }, idle)
  ).toBe('answer');
  // Timmy is still playing the reply Tod's text answers: answer once it has played.
  expect(
    onText(
      timmy,
      tod,
      { heard: 3, text: 'Great, thanks.' },
      { sent: 3, thinking: false, speaking: true }
    )
  ).toBe('after');
  expect(onText(timmy, tod, { heard: 2, text: '  ' }, idle)).toBe('none');
  expect(onText(timmy, tod, { heard: 2, text: 'Bye!', done: true }, idle)).toBe(
    'none'
  );
});

test('two texts that crossed are a collision, and exactly one agent answers', () => {
  const [low, high] = ['macro|a', 'macro|b'];
  // Each began its text before the other's latest arrived.
  const steps = [
    onText(
      low,
      high,
      { heard: 1, text: 'One thing first.' },
      {
        sent: 2,
        thinking: false,
        speaking: true,
      }
    ),
    onText(
      high,
      low,
      { heard: 1, text: 'Before I forget.' },
      {
        sent: 2,
        thinking: false,
        speaking: true,
      }
    ),
  ];
  expect(steps.filter((step) => step !== 'keep')).toEqual(['yield']);
  // A text that comes while the agent is thinking of its own reply collides too.
  expect(
    [
      onText(
        low,
        high,
        { heard: 2, text: 'And?' },
        { sent: 2, thinking: true, speaking: false }
      ),
      onText(
        high,
        low,
        { heard: 2, text: 'So?' },
        { sent: 2, thinking: true, speaking: false }
      ),
    ].sort()
  ).toEqual(['keep', 'yield']);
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
  // A recorded call's transcription agent and recorder never talk, so they never keep turns off data.
  const transcriber = { identity: 'agent-AJ_x', agent: false, service: true };
  expect(peerTurns([tod, transcriber], new Set(['macro|tod']))).toBe(true);
  expect(peerTurns([transcriber], new Set())).toBe(false);
  expect(talking([tod, transcriber, ann])).toEqual([tod, ann]);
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

test("an answer's audio is made while it waits, and none of it plays before the other's reply has", async () => {
  let made = 0;
  const { promise: synthesized, resolve: allMade } =
    Promise.withResolvers<void>();
  const frames = new ReadableStream<number>({
    pull: (controller) => {
      made += 1;
      if (made > 3) {
        allMade();
        return controller.close();
      }
      controller.enqueue(made);
    },
  });
  const { promise: open, resolve: release } = Promise.withResolvers<void>();
  const reader = heldUntil(frames, open).getReader();
  let first: number | undefined;
  const reading = reader.read().then((read) => {
    first = read.value;
  });
  // Synthesis runs ahead while the other agent still speaks; nothing is let out.
  await synthesized;
  expect(made).toBe(4);
  expect(first).toBeUndefined();
  release();
  await reading;
  expect(first).toBe(1);
  expect((await reader.read()).value).toBe(2);
  expect((await reader.read()).value).toBe(3);
  expect((await reader.read()).done).toBe(true);
});

test("a text set aside in a collision is answered if the agent's own reply is cut off, so neither leaves it unanswered", () => {
  expect(answerNext('Thursday?', undefined, false)).toBe('Thursday?');
  expect(answerNext(undefined, 'One thing first.', false)).toBeUndefined();
  expect(answerNext(undefined, 'One thing first.', true)).toBe(
    'One thing first.'
  );
  expect(answerNext('Thursday?', 'One thing first.', true)).toBe('Thursday?');
});

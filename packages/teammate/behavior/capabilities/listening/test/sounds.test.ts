import { expect, test } from 'bun:test';
import { soundsAnswer, soundsRequest } from '../sounds.ts';

test('a window goes to the model inline as WAV, with what the agent listens for', () => {
  const body = soundsRequest({
    name: 'Ada',
    purpose: 'note when the frogs start',
    listenFor: 'a frog croaking',
    seconds: 10,
    wav: new Uint8Array([82, 73, 70, 70]),
  });
  const [text, audio] = body.contents[0]?.parts ?? [];
  expect(text?.text).toContain('It is listening for: a frog croaking');
  expect(audio?.inlineData).toEqual({
    mimeType: 'audio/wav',
    data: 'UklGRg==',
  });
  expect(body.generationConfig).toEqual({
    responseMimeType: 'application/json',
  });
});

test("the model's JSON answer is read, with its token counts", () => {
  expect(
    soundsAnswer({
      candidates: [
        {
          content: {
            parts: [
              {
                text: '{"sounds":["dog barking"],"music":null,"heard":true,"what":"A dog barks."}',
              },
            ],
          },
        },
      ],
      usageMetadata: { promptTokenCount: 312, candidatesTokenCount: 24 },
    })
  ).toEqual({
    report: {
      sounds: ['dog barking'],
      music: null,
      heard: true,
      what: 'A dog barks.',
    },
    inputTokens: 312,
    outputTokens: 24,
  });
});

test('an answer that is not the report is refused', () => {
  expect(() =>
    soundsAnswer({ candidates: [{ content: { parts: [{ text: 'a dog' }] } }] })
  ).toThrow();
  expect(() => soundsAnswer({ candidates: [] })).toThrow();
});

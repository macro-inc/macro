import { expect, test } from 'bun:test';
import { capOutput, estimatedTokens } from '../side.ts';

test("the answer's token cap goes in each API's own field, and an API it doesn't know is refused", () => {
  expect(
    capOutput(
      'anthropic-messages',
      { model: 'claude-test', max_tokens: 64_000, messages: [] },
      1_024
    )
  ).toEqual({ model: 'claude-test', max_tokens: 1_024, messages: [] });
  expect(
    capOutput(
      'openai-responses',
      { model: 'gpt-test', input: [], max_output_tokens: 32_000 },
      1_024
    )
  ).toEqual({ model: 'gpt-test', input: [], max_output_tokens: 1_024 });
  expect(
    capOutput(
      'google-generative-ai',
      {
        model: 'gemini-test',
        contents: [],
        config: { maxOutputTokens: 8_192, temperature: 0 },
      },
      1_024
    )
  ).toEqual({
    model: 'gemini-test',
    contents: [],
    config: { maxOutputTokens: 1_024, temperature: 0 },
  });
  expect(
    capOutput(
      'anthropic-messages',
      { model: 'claude-test', max_tokens: 500 },
      1_024
    )
  ).toEqual({ model: 'claude-test', max_tokens: 500 });
  expect(capOutput('bedrock-converse-stream', { messages: [] }, 1_024)).toBe(
    undefined
  );
});

test('a request is estimated at three characters a token, and an image at no more than 1,600', () => {
  expect(estimatedTokens({ text: 'a'.repeat(2_990) })).toBe(1_001);
  expect(
    estimatedTokens({
      content: [{ type: 'image', data: 'QUFB'.repeat(5_000) }],
    })
  ).toBe(
    Math.ceil(
      JSON.stringify({ content: [{ type: 'image', data: '' }] }).length / 3
    ) + 1_600
  );
});

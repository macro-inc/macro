import { expect, test } from 'bun:test';
import { type Queued, Queued as QueuedSchema } from '../entry.ts';
import { replyPrompt, rescueTask } from '../prompt.ts';

const traceparent = `00-${'1'.repeat(32)}-${'2'.repeat(16)}-01`;
const message: Queued = {
  id: 'm1',
  root: 'm1',
  thread: null,
  dm: true,
  from: 'Ada',
  sender_id: 'macro|ada@example.com',
  at: '2026-11-19T12:00:00Z',
  text: 'make a channel',
  channel_id: 'dm1',
  channel: 'Ada',
  mentioned: false,
  p: { addressed: 1 },
  traceparent,
};
const conversation = { channelId: 'dm1', channel: 'Ada', messages: [message] };

test("a queued message's trace context never reaches the model", () => {
  const reply = replyPrompt(conversation, []);
  const rescue = rescueTask(conversation, 'failed');
  for (const prompt of [reply, rescue]) {
    expect(prompt).toContain('make a channel');
    expect(prompt).not.toContain('traceparent');
    expect(prompt).not.toContain(traceparent);
  }
});

test("a conversation's recent calls come after its history, and only when there were any", () => {
  expect(replyPrompt(conversation, [])).not.toContain('## Calls');
  expect(
    replyPrompt(
      conversation,
      [],
      ['10:00 (callId c1): Ada and you agreed on Tuesday.']
    )
  ).toEndWith(
    '## Calls in this conversation\n- 10:00 (callId c1): Ada and you agreed on Tuesday.'
  );
});

test('the prompt is what it was without telemetry', () => {
  const { traceparent: _, ...untraced } = message;
  const plain = { ...conversation, messages: [untraced] };
  expect(replyPrompt(conversation, [])).toBe(replyPrompt(plain, []));
  expect(rescueTask(conversation, 'failed')).toBe(rescueTask(plain, 'failed'));
});

test('a malformed or all-zero trace context is dropped when a queued message is read back', () => {
  expect(
    QueuedSchema.parse({ ...message, traceparent: 'not-a-trace' }).traceparent
  ).toBeUndefined();
  for (const zeroed of [
    `00-${'0'.repeat(32)}-${'2'.repeat(16)}-01`,
    `00-${'1'.repeat(32)}-${'0'.repeat(16)}-01`,
  ])
    expect(
      QueuedSchema.parse({ ...message, traceparent: zeroed }).traceparent
    ).toBeUndefined();
  expect(QueuedSchema.parse(message).traceparent).toBe(traceparent);
});

import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { describe, expect, it } from 'vitest';
import {
  isAboveView,
  latestPrompt,
  morphSource,
  pinFrame,
  sentPromptKey,
  shouldPin,
  stepPin,
} from './pinned-prompt';

const message = (
  turn: number,
  author: FoldedMessage['author'],
  text: string
): FoldedMessage => ({
  agentSessionId: '019a0000-0000-7000-8000-000000000001',
  key: `${turn}:${author.kind}`,
  turn,
  author,
  parts: text ? [{ kind: 'text', text }] : [],
  requestId: null,
  stop: null,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
});

const person = { kind: 'user' as const, userId: 'macro|owner@example.com' };
const nobody = { kind: 'user' as const, userId: null };
const agent = { kind: 'agent' as const };

describe('latestPrompt', () => {
  it('returns the newest prompt as one plain line', () => {
    const prompt = latestPrompt([
      message(1, person, 'first ask'),
      message(1, agent, 'answer'),
      message(2, person, '**Fix** the\n\n- login `bug`'),
      message(2, agent, 'working on it'),
    ]);
    expect(prompt?.message.turn).toBe(2);
    expect(prompt?.text).toBe('Fix the login bug');
  });

  it('keeps a mention apart from the word typed right after it', () => {
    const channel = JSON.stringify({
      documentId: '019a0000-0000-7000-8000-000000000002',
      documentName: 'design-review',
      blockName: 'channel',
    });
    const prompt = latestPrompt([
      message(
        1,
        person,
        `<m-document-mention>${channel}</m-document-mention>is this right? <m-document-mention>${channel}</m-document-mention><m-document-mention>${channel}</m-document-mention>, again`
      ),
    ]);
    expect(prompt?.text).toBe(
      'design-review is this right? design-review design-review, again'
    );
  });

  it('skips notifications nobody sent and prompts without text', () => {
    const prompt = latestPrompt([
      message(1, person, 'the real ask'),
      message(
        2,
        nobody,
        '<system_notification source="github">CI passed</system_notification>'
      ),
      message(3, person, ''),
    ]);
    expect(prompt?.message.turn).toBe(1);
  });

  it('names the files of a prompt that is only attachments', () => {
    const photo: FoldedMessage = {
      ...message(2, person, ''),
      parts: [
        {
          kind: 'attachment',
          uri: 'https://example.com/a.png',
          name: 'screenshot.png',
          mimeType: 'image/png',
          size: null,
        },
      ],
    };
    const prompt = latestPrompt([message(1, person, 'first ask'), photo]);
    expect(prompt?.message.turn).toBe(2);
    expect(prompt?.text).toBe('screenshot.png');
  });

  it('has nothing to pin before anyone prompts', () => {
    expect(latestPrompt([message(1, agent, 'hello')])).toBeUndefined();
  });
});

describe('isAboveView', () => {
  const keys = ['a', 'b', 'c'];

  it('is true once the view starts below the prompt', () => {
    expect(isAboveView(keys, 'a', 'b')).toBe(true);
  });

  it('is false while the prompt is the first visible row or below it', () => {
    expect(isAboveView(keys, 'b', 'b')).toBe(false);
    expect(isAboveView(keys, 'c', 'a')).toBe(false);
  });

  it('is false without a laid-out view', () => {
    expect(isAboveView(keys, 'a', undefined)).toBe(false);
  });
});

describe('shouldPin', () => {
  it('pins only once the whole bubble has left the view', () => {
    // In full view, and partly scrolled away: stays in place.
    expect(shouldPin({ top: 200, height: 80 }, 0, false)).toBe(false);
    expect(shouldPin({ top: -79, height: 80 }, 0, false)).toBe(false);
    // Its bottom at or past the view's top edge: pinned.
    expect(shouldPin({ top: -80, height: 80 }, 0, false)).toBe(true);
    expect(shouldPin({ top: -900, height: 80 }, 0, false)).toBe(true);
  });

  it('measures from below a floating header on phones', () => {
    expect(shouldPin({ top: -10, height: 80 }, 64, false)).toBe(false);
    expect(shouldPin({ top: -16, height: 80 }, 64, true)).toBe(true);
  });

  it('unpins as soon as any of the bubble is back in view', () => {
    expect(shouldPin({ top: -79, height: 80 }, 0, true)).toBe(false);
  });

  it('never pins a prompt a short transcript cannot scroll away', () => {
    // A bubble that grows while a reply streams under it is still in view.
    for (const height of [40, 400, 4000])
      expect(shouldPin({ top: 16, height }, 0, false)).toBe(false);
  });

  it('falls back to row order while the bubble is not laid out', () => {
    expect(shouldPin(undefined, 0, true)).toBe(true);
    expect(shouldPin(undefined, 0, false)).toBe(false);
  });
});

describe('stepPin', () => {
  it('runs on time alone and always lands on its target', () => {
    let progress = 0;
    for (let frame = 0; frame < 30; frame++)
      progress = stepPin(progress, 1, 16, 280);
    expect(progress).toBe(1);
    for (let frame = 0; frame < 30; frame++)
      progress = stepPin(progress, 0, 16, 280);
    expect(progress).toBe(0);
  });

  it('never overshoots, even after a long frame', () => {
    expect(stepPin(0.9, 1, 1000, 280)).toBe(1);
    expect(stepPin(0.1, 0, 1000, 280)).toBe(0);
  });

  it('turns around from where it is when the target flips', () => {
    const half = stepPin(0, 1, 140, 280);
    expect(half).toBeCloseTo(0.5);
    expect(stepPin(half, 0, 70, 280)).toBeCloseTo(0.25);
  });

  it('holds still at its target and jumps there without a duration', () => {
    expect(stepPin(1, 1, 16, 280)).toBe(1);
    expect(stepPin(0, 0, 16, 280)).toBe(0);
    expect(stepPin(0.4, 1, 0, 0)).toBe(1);
  });
});

describe('morphSource', () => {
  const pin = { left: 140, top: 8, width: 160, height: 36 };

  it('starts a bubble far above the view just past its top edge', () => {
    expect(
      morphSource({ left: 100, top: -2000, width: 200, height: 80 }, pin, 0)
    ).toEqual({ left: 100, top: -80, width: 200, height: 80 });
  });

  it('follows a bubble that is partly back in view', () => {
    const bubble = { left: 100, top: -20, width: 200, height: 80 };
    expect(morphSource(bubble, pin, 0)).toEqual(bubble);
  });

  it('starts as the pin just above the view without a bubble', () => {
    expect(morphSource(undefined, pin, 64)).toEqual({ ...pin, top: 28 });
  });
});

describe('pinFrame', () => {
  const bubble = { left: 100, top: 300, width: 200, height: 80 };
  const pin = { left: 140, top: 8, width: 160, height: 36 };

  it('starts on the bubble and lands on the pin', () => {
    const start = pinFrame(bubble, 24, pin, 0);
    expect(start.rect).toEqual(bubble);
    expect(start.radius).toBe(24);
    expect(start.contentOpacity).toBe(1);
    expect(start.lineOpacity).toBe(0);
    const end = pinFrame(bubble, 24, pin, 1);
    expect(end.rect).toEqual(pin);
    expect(end.radius).toBe(18);
    expect(end.contentOpacity).toBe(0);
    expect(end.lineOpacity).toBe(1);
  });

  it('fades the bubble content out before the pin text comes in', () => {
    const early = pinFrame(bubble, 24, pin, 0.25);
    expect(early.contentOpacity).toBeGreaterThan(0);
    expect(early.lineOpacity).toBe(0);
    const mid = pinFrame(bubble, 24, pin, 0.5);
    expect(mid.contentOpacity).toBe(0);
    expect(mid.lineOpacity).toBeGreaterThan(0);
    expect(mid.rect.top).toBeLessThan(bubble.top);
    expect(mid.rect.top).toBeGreaterThan(pin.top);
  });
});

describe('sentPromptKey', () => {
  const sent = (turn: number, text: string): FoldedMessage => ({
    ...message(turn, person, text),
    pending: true,
  });
  const stop = (turn: number): FoldedMessage => ({
    ...message(turn, person, ''),
    pending: true,
    parts: [
      {
        kind: 'control',
        control: { kind: 'stop' },
        outcome: { kind: 'pending' },
      },
    ],
  });
  const history = [message(1, person, 'first ask'), message(1, agent, 'hi')];

  it('names the prompt this client sent until the log confirms it', () => {
    expect(sentPromptKey([...history, sent(2, 'next ask')])).toBe(
      '019a0000-0000-7000-8000-000000000001:2:user'
    );
    expect(
      sentPromptKey([...history, message(2, person, 'next ask')])
    ).toBeUndefined();
  });

  it('still names the sent prompt once the reply streams below it', () => {
    expect(
      sentPromptKey([
        ...history,
        sent(2, 'next ask'),
        { ...message(2, agent, 'working on it'), pending: true },
      ])
    ).toBe('019a0000-0000-7000-8000-000000000001:2:user');
  });

  it('names nothing for a Stop or a model change sent after a confirmed prompt', () => {
    expect(sentPromptKey([...history, stop(2)])).toBeUndefined();
  });

  it('names nothing while only the agent is writing', () => {
    expect(
      sentPromptKey([
        message(1, person, 'first ask'),
        { ...message(1, agent, 'hi'), pending: true },
      ])
    ).toBeUndefined();
  });
});

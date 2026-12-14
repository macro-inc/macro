/**
 * The prompt a long reply answers, for the banner pinned over the transcript
 * once that prompt has scrolled completely out of view, and the prompt this client just sent,
 * which the transcript scrolls to. Plain functions of the fold; the
 * transcript wraps them in memos.
 */

import { plainMessageLine } from '@core/util/plain-message-line';
import { stripAgentContext } from '@macro-inc/lexical-core/utils/parsers';
import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { isControlMessage } from './control-message';
import { notificationMessageParts } from './notification-message';

/**
 * The newest prompt a person sent, flattened to one line. Event
 * notifications the harness wrote are skipped (nobody sent them). A prompt
 * that is only attachments (a photo sent from a phone) reads as their names;
 * a user message with neither text nor attachments is not a prompt.
 */
export function latestPrompt(
  messages: readonly FoldedMessage[]
): { message: FoldedMessage; text: string } | undefined {
  for (let index = messages.length - 1; index >= 0; index--) {
    const message = messages[index]!;
    if (message.author.kind !== 'user') continue;
    if (notificationMessageParts(message)) continue;
    const text = plainMessageLine(
      message.parts
        .map((part) =>
          part.kind === 'text' ? stripAgentContext(part.text) : ''
        )
        .join('\n')
    );
    if (text) return { message, text };
    const files = message.parts
      .map((part) => (part.kind === 'attachment' ? part.name : ''))
      .filter(Boolean)
      .join(', ');
    if (files) return { message, text: files };
  }
  return undefined;
}

/**
 * The prompt's row sits above the first visible row: the reader has
 * scrolled past it into the reply. Unknown rows (not yet laid out, or the
 * prompt below the view) never count.
 */
export function isAboveView(
  keys: readonly string[],
  key: string,
  firstVisible: string | undefined
): boolean {
  if (firstVisible === undefined) return false;
  const index = keys.indexOf(key);
  const first = keys.indexOf(firstVisible);
  return index >= 0 && first >= 0 && index < first;
}

export type Rect = { left: number; top: number; width: number; height: number };

/**
 * Whether the prompt should be pinned: only once its bubble has left the
 * view completely (its bottom at or above the view's top edge), and no
 * longer once any of it is back in view. A bubble that is only partly
 * scrolled away stays in place, so a transcript that can't scroll the
 * prompt out (a short reply, the end of a stream) never pins it. Without
 * a laid-out bubble (its row is virtualized away) the row order decides.
 */
export function shouldPin(
  bubble: { top: number; height: number } | undefined,
  viewTop: number,
  aboveView: boolean
): boolean {
  if (!bubble) return aboveView;
  return bubble.top + bubble.height <= viewTop;
}

/**
 * Advance the morph `elapsed` ms toward `target` (0: the bubble in place,
 * 1: the pin). Time alone moves it, never scroll position, so it always
 * runs to its end; a flip of the target mid-way turns it around from where
 * it is.
 */
export function stepPin(
  progress: number,
  target: 0 | 1,
  elapsed: number,
  duration: number
): number {
  if (duration <= 0) return target;
  const step = Math.max(0, elapsed) / duration;
  return target > progress
    ? Math.min(target, progress + step)
    : Math.max(target, progress - step);
}

/**
 * The bubble-side end of the morph. The bubble is out of view when the
 * morph starts (or still partly there when it grows back), so a bubble
 * far above the view starts just past the view's top edge, not from where
 * it scrolled to; an unmounted one starts as the pin itself, just above it.
 */
export function morphSource(
  bubble: Rect | undefined,
  pin: Rect,
  viewTop: number
): Rect {
  if (!bubble) return { ...pin, top: viewTop - pin.height };
  return { ...bubble, top: Math.max(bubble.top, viewTop - bubble.height) };
}

/** One frame of the morph from the bubble in the transcript to the pin. */
export type PinFrame = {
  rect: Rect;
  radius: number;
  /** The bubble's own content, fading out as the shape shrinks. */
  contentOpacity: number;
  /** The one-line pin text, fading in as the shape lands. */
  lineOpacity: number;
  /** The pin's lift off the transcript. */
  shadowOpacity: number;
};

export function pinFrame(
  bubble: Rect,
  bubbleRadius: number,
  pin: Rect,
  progress: number
): PinFrame {
  const t = easeInOut(clamp01(progress));
  return {
    rect: {
      left: lerp(bubble.left, pin.left, t),
      top: lerp(bubble.top, pin.top, t),
      width: lerp(bubble.width, pin.width, t),
      height: lerp(bubble.height, pin.height, t),
    },
    radius: lerp(bubbleRadius, pin.height / 2, t),
    // Staggered, not crossed: two lines of text over each other read as a smear.
    contentOpacity: 1 - smoothstep(0, 0.4, progress),
    lineOpacity: smoothstep(0.25, 0.7, progress),
    shadowOpacity: smoothstep(0.3, 1, progress),
  };
}

function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

function lerp(from: number, to: number, t: number): number {
  return from + (to - from) * t;
}

function easeInOut(t: number): number {
  return t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
}

function smoothstep(edge0: number, edge1: number, value: number): number {
  const t = clamp01((value - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

/**
 * The row key of the prompt this client just sent: the newest user message
 * that is not a control (Stop, a model or setting change), while the log has
 * not confirmed it yet. A reply streaming in, or a prompt someone sent from
 * elsewhere, never has one.
 */
export function sentPromptKey(
  messages: readonly FoldedMessage[]
): string | undefined {
  for (let index = messages.length - 1; index >= 0; index--) {
    const message = messages[index]!;
    if (message.author.kind !== 'user' || isControlMessage(message)) continue;
    return message.pending
      ? `${message.agentSessionId}:${message.key}`
      : undefined;
  }
  return undefined;
}

/**
 * A call's result, cut to a size a run can hold. Pure.
 */

type Item = Readonly<Record<string, unknown>>;

/** What a call gives back: the shape `call` returns, whose JSON the limit is on. */
export type Payload = {
  readonly kind: 'ok';
  readonly isError: boolean;
  readonly content: readonly Item[];
  readonly structuredContent: Item | undefined;
  readonly truncated: boolean;
};

export type Kept = {
  readonly payload: Payload;
  /** The size of the payload, as JSON. */
  readonly bytes: number;
};

const encoder = new TextEncoder();
const size = (value: unknown): number =>
  encoder.encode(JSON.stringify(value)).length;

/** A text item cut to at most `room` bytes as JSON, or undefined if not even its frame fits. */
const cutText = (item: Item, room: number): Item | undefined => {
  const { text } = item;
  if (item.type !== 'text' || typeof text !== 'string') return undefined;
  const frame = size({ ...item, text: '' });
  if (frame >= room) return undefined;
  // Halve until it fits: JSON escapes make bytes and characters differ.
  let length = Math.min(text.length, room - frame);
  while (length > 0 && size({ ...item, text: text.slice(0, length) }) > room)
    length = Math.floor(length / 2);
  return length === 0 ? undefined : { ...item, text: text.slice(0, length) };
};

/**
 * The payload of a result, in at most `limit` bytes as JSON, its frame
 * (the fields, the brackets, the commas) included. Content items are kept
 * in order: the first that doesn't fit is cut if it is text, and the rest
 * are dropped. Structured content is kept only if it fits after them.
 */
export const keep = (
  isError: boolean,
  content: readonly Item[],
  structuredContent: Item | undefined,
  limit: number
): Kept => {
  const payload = (
    items: readonly Item[],
    structured: Item | undefined,
    truncated: boolean
  ): Payload => ({
    kind: 'ok',
    isError,
    content: items,
    structuredContent: structured,
    truncated,
  });
  // The empty frame, with `truncated` at its longer spelling.
  let used = size(payload([], undefined, false));
  const kept: Item[] = [];
  let truncated = false;
  for (const item of content) {
    const separator = kept.length === 0 ? 0 : 1;
    const bytes = size(item) + separator;
    if (used + bytes <= limit) {
      kept.push(item);
      used += bytes;
      continue;
    }
    truncated = true;
    const cut = cutText(item, limit - used - separator);
    if (cut !== undefined) {
      kept.push(cut);
      used += size(cut) + separator;
    }
    break;
  }
  const withStructured = payload(kept, structuredContent, truncated);
  const whole =
    structuredContent === undefined || truncated
      ? undefined
      : size(withStructured);
  const final =
    whole !== undefined && whole <= limit
      ? withStructured
      : payload(kept, undefined, truncated || structuredContent !== undefined);
  return { payload: final, bytes: size(final) };
};

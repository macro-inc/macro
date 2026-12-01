/**
 * A call's result, cut to a size a run can hold. Pure.
 */

type Item = Readonly<Record<string, unknown>>;

export type Kept = {
  readonly content: readonly Item[];
  readonly structuredContent: Item | undefined;
  readonly truncated: boolean;
  /** The size of what is kept, as JSON. */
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
 * The content items that fit in `limit` bytes, in order: the first that
 * doesn't fit is cut if it is text, and the rest are dropped. Structured
 * content is kept only if it fits after them.
 */
export const keep = (
  content: readonly Item[],
  structuredContent: Item | undefined,
  limit: number
): Kept => {
  const kept: Item[] = [];
  let used = 0;
  let truncated = false;
  for (const item of content) {
    const bytes = size(item);
    if (used + bytes <= limit) {
      kept.push(item);
      used += bytes;
      continue;
    }
    truncated = true;
    const cut = cutText(item, limit - used);
    if (cut !== undefined) {
      kept.push(cut);
      used += size(cut);
    }
    break;
  }
  if (structuredContent === undefined)
    return { content: kept, structuredContent, truncated, bytes: used };
  const structured = size(structuredContent);
  if (!truncated && used + structured <= limit)
    return {
      content: kept,
      structuredContent,
      truncated,
      bytes: used + structured,
    };
  return {
    content: kept,
    structuredContent: undefined,
    truncated: true,
    bytes: used,
  };
};

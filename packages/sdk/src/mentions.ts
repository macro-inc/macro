import type { SimpleMention } from '../generated/storage/types.gen';

export type { SimpleMention };

/** The two things a mentionable entity contributes to a message. */
export interface MentionPart {
  /** The `<m-*>` tag written into the message content. */
  tag: string;
  /**
   * The parallel entry the backend uses for notifications and permissions.
   * None for an item a message must never share, such as an email thread
   * (posting one would grant the channel access to it), or one with no
   * Macro entity, such as a pull request.
   */
  mention?: SimpleMention;
}

/** Anything that can be dropped into a {@link msg} template as a mention. */
export interface Mentionable {
  toMention(): MentionPart;
}

/** Anything that renders as a card in a message: see {@link card}. */
export interface Cardable {
  toCard(): MentionPart;
}

/** The `<m-document-card>` wire form, routed by `blockName` in the app. */
export interface DocumentCardData {
  documentId: string;
  documentName: string;
  blockName: string;
  blockParams?: Record<string, unknown>;
}

/** A card part: the `<m-document-card>` tag, and the mention it carries, if any. */
export function documentCard(
  data: DocumentCardData,
  mention?: SimpleMention,
): MentionPart {
  return {
    tag: wrapXml('m-document-card', data),
    ...(mention === undefined ? {} : { mention }),
  };
}

/**
 * An item as a card in a {@link msg} template, instead of an inline chip: an
 * email thread, a calendar event, a task, an agent session or a pull request.
 * A card is a block of its own, so it is written on its own lines: text
 * around it stays a paragraph before or after it.
 *
 * @example
 * chat.send(msg`Found it:${card(thread)}Want a reply drafted?`);
 */
export function card(item: Cardable): Mentionable {
  return {
    toMention: () => {
      const part = item.toCard();
      return { ...part, tag: `\n\n${part.tag}\n\n` };
    },
  };
}

/** What may be interpolated into a {@link msg} template: a mention, or plain text. */
export type Interpolation = Mentionable | string | number;

/** A composed message body: content with embedded tags, and the matching mentions. */
export interface RichMessage {
  content: string;
  mentions: SimpleMention[];
}

const TAG_JSON_ESCAPES: Record<string, string> = {
  '<': '\\u003c',
  '>': '\\u003e',
  '&': '\\u0026',
};

/**
 * Serialize a mention node to its `<tag>{json}</tag>` wire form. Readers take
 * everything up to the first closing tag, so `<`, `>` and `&` in the JSON are
 * written as `\u` escapes: a document named `</m-document-mention>` would
 * otherwise end the tag early. Decoding the JSON restores the original text.
 */
export function wrapXml(tag: string, data: unknown): string {
  const json = JSON.stringify(data).replace(
    /[<>&]/g,
    (char) => TAG_JSON_ESCAPES[char] ?? char,
  );
  return `<${tag}>${json}</${tag}>`;
}

function isMentionable(value: Interpolation): value is Mentionable {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof value.toMention === 'function'
  );
}

/**
 * A date or time chip. For a whole day pass the local calendar date
 * (`2025-12-01`), never midnight UTC; for a moment, a full ISO 8601
 * timestamp with the reader's UTC offset. `label` is what it shows, such
 * as "Mon, Dec 1" or "3:00 PM".
 */
export function dateChip(date: string, label: string): Mentionable {
  return {
    toMention: () => ({
      tag: wrapXml('m-date-mention', { date, displayFormat: label }),
    }),
  };
}

/** The `@here` group mention. */
export const here: Mentionable = {
  toMention: () => ({
    tag: wrapXml('m-group-mention', { groupAlias: 'here' }),
    mention: { entity_type: 'group', entity_id: 'here' },
  }),
};

/**
 * Compose a rich message. Interpolate mentions (a {@link User}, {@link Document},
 * {@link here}, …) or plain strings. Each mention writes its `<m-*>` tag into the
 * content *and* adds itself to `mentions[]`, so the two can never drift; strings
 * are inserted as-is, so markdown like `**bold**` passes through untouched.
 *
 * @example
 * channel.send(msg`Hey ${user}, see ${doc}. cc ${here}`);
 * channel.send(msg`Status: ${status} — see ${doc}`);
 */
export function msg(
  strings: TemplateStringsArray,
  ...values: Interpolation[]
): RichMessage {
  let content = '';
  const mentions: SimpleMention[] = [];

  for (const [i, string] of strings.entries()) {
    content += string;

    const value = values[i];
    if (value === undefined) continue;
    if (isMentionable(value)) {
      const part = value.toMention();
      content += part.tag;
      if (part.mention !== undefined) mentions.push(part.mention);
    } else {
      content += String(value);
    }
  }

  return { content, mentions: dedupe(mentions) };
}

function dedupe(mentions: SimpleMention[]): SimpleMention[] {
  const seen = new Set<string>();
  return mentions.filter((m) => {
    const key = `${m.entity_type}:${m.entity_id}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** Normalize a plain string or a {@link RichMessage} to the wire shape. */
export function toBody(body: string | RichMessage): RichMessage {
  return typeof body === 'string' ? { content: body, mentions: [] } : body;
}

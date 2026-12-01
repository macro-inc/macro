/**
 * Text the agent reads, marked as data: a `<data>` block that what it holds
 * can't close or open, because any `<data` or `</data` inside is defused
 * first. The charter's trust section says what a block means: never an
 * order, whoever it claims to be from.
 */

/** What a block holds, so the agent knows what it is reading. */
export type DataKind =
  | 'message'
  | 'history'
  | 'email'
  | 'page'
  | 'document'
  | 'program'
  | 'event';

/** Invisible characters a tag could be split with. */
const invisible = '[\\s\\u00ad\\u200b-\\u200f\\u2060\\ufeff]*';
/**
 * Anything a reader could take for `<data` or `</data`: the angle bracket
 * as itself, fullwidth or an HTML entity, the slash plain or fullwidth, with
 * spaces or invisible characters between.
 */
const tag = new RegExp(
  `(?:<|＜|&lt;|&#0*60;|&#x0*3c;)${invisible}([/／]?)${invisible}(d${invisible}a${invisible}t${invisible}a)(?![\\w-])`,
  'gi'
);
/** What a defused tag's `<` becomes: it reads the same, and opens nothing. */
const defused = '‹';

/** The text with every `<data` and `</data` defused, and how many there were. */
export const defuse = (
  text: string
): { readonly text: string; readonly defused: number } => {
  let count = 0;
  const safe = text.replace(tag, (_, slash: string) => {
    count += 1;
    return `${defused}${slash === '' ? '' : '/'}data`;
  });
  return { text: safe, defused: count };
};

const attribute = /^[a-z_]+$/;

/** An attribute value as a block's opening tag carries it: quotes and angle brackets can't break out. */
const quoted = (value: string): string =>
  `"${value.replace(/[&"<>]/g, (character) => `&#${character.charCodeAt(0)};`)}"`;

/**
 * The text as a data block of this kind, with these attributes (what the
 * runtime knows of it, e.g. who sent it as Macro verified it). `defused` is
 * how many tags the text tried to bring in: a sign of injection, for spans.
 */
export const asData = (
  kind: DataKind,
  text: string,
  attributes: Readonly<Record<string, string>> = {}
): { readonly block: string; readonly defused: number } => {
  const names = Object.keys(attributes);
  const bad = names.find((name) => !attribute.test(name));
  if (bad !== undefined) throw new Error(`data: bad attribute name ${bad}`);
  const safe = defuse(text);
  const opening = [
    `kind=${quoted(kind)}`,
    ...names.map((name) => `${name}=${quoted(attributes[name] ?? '')}`),
  ].join(' ');
  return {
    block: `<data ${opening}>\n${safe.text}\n</data>`,
    defused: safe.defused,
  };
};

export type ExclusionCounts = Record<string, { skip: number; atom: number }>;

export function countExclusion(
  counts: ExclusionCounts,
  id: string,
  mode: 'skip' | 'atom'
) {
  counts[id] ??= { skip: 0, atom: 0 };
  counts[id][mode] += 1;
}

const FORMAT: Partial<Record<string, string>> = {
  b: 'b',
  strong: 'b',
  i: 'i',
  em: 'i',
  s: 's',
  del: 's',
  strike: 's',
  u: 'u',
};
const DROP = new Set(['script', 'style', 'template']);

export function isFormatTag(tag: string): boolean {
  return FORMAT[tag] !== undefined;
}

function keyed(doc: Document, tag: 'span' | 'a', key: string) {
  const element = doc.createElement(tag);
  element.setAttribute('k', key);
  return element;
}

/**
 * The one translation wire format, for outgoing exports and incoming replies:
 * text, b/i/s/u, empty `span[k]` placeholders and `a[k]` with children. Builds
 * fresh nodes in `doc`; every other element is unwrapped and every attribute
 * but `k` dropped, so parsed DOM is never inserted.
 */
export function normalize(
  node: Node,
  doc: Document,
  formats: readonly string[] = []
): Node[] {
  if (node.nodeType === Node.TEXT_NODE)
    return [doc.createTextNode(node.textContent ?? '')];
  if (!(node instanceof Element) || DROP.has(node.localName)) return [];

  const children = (active: readonly string[]) =>
    [...node.childNodes].flatMap((child) => normalize(child, doc, active));
  const key = node.getAttribute('k');
  if (key && node.localName === 'span') return [keyed(doc, 'span', key)];
  if (key && node.localName === 'a') {
    const link = keyed(doc, 'a', key);
    link.append(...children(formats));
    return [link];
  }

  // Nested duplicates (Lexical exports bold as <b><strong>) collapse to one tag.
  const format = FORMAT[node.localName];
  if (!format || formats.includes(format)) return children(formats);
  const element = doc.createElement(format);
  element.append(...children([...formats, format]));
  return [element];
}

/** Serialize a block's children in the wire format. */
export function normalizedHtml(parent: ParentNode): string {
  const doc = document.implementation.createHTMLDocument('');
  doc.body.append(
    ...[...parent.childNodes].flatMap((child) => normalize(child, doc))
  );
  return doc.body.innerHTML;
}

/**
 * Parse an untrusted reply inertly and rebuild it in the wire format inside `doc`.
 * Template contents never run or load, and fragment parsing keeps leading spaces.
 */
export function normalizedReply(html: string, doc: Document): Node[] {
  const template = document.createElement('template');
  template.innerHTML = html;
  return [...template.content.childNodes].flatMap((child) =>
    normalize(child, doc)
  );
}

export function hasLetters(text: string | null): boolean {
  return /\p{L}/u.test(text ?? '');
}

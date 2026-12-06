export type ExclusionCounts = Record<string, { skip: number; atom: number }>;

export function countExclusion(
  counts: ExclusionCounts,
  id: string,
  mode: 'skip' | 'atom'
) {
  counts[id] ??= { skip: 0, atom: 0 };
  counts[id][mode] += 1;
}

const FORMAT_TAGS = new Set([
  'b',
  'strong',
  'i',
  'em',
  's',
  'del',
  'strike',
  'u',
]);
const DROP = new Set(['script', 'style', 'template']);

export function isFormatTag(tag: string): boolean {
  return FORMAT_TAGS.has(tag);
}

function keyed(doc: Document, tag: 'span' | 'a', key: string) {
  const element = doc.createElement(tag);
  element.setAttribute('k', key);
  return element;
}

/**
 * The one translation wire format, for outgoing exports and incoming replies:
 * text, formatting tags, empty `span[k]` placeholders and `a[k]` with children.
 * Builds fresh nodes in `doc`; every other element is unwrapped and every
 * attribute but `k` dropped, so parsed DOM is never inserted.
 */
export function normalize(node: Node, doc: Document): Node[] {
  if (node.nodeType === Node.TEXT_NODE)
    return [doc.createTextNode(node.textContent ?? '')];
  if (!(node instanceof Element) || DROP.has(node.localName)) return [];

  const children = [...node.childNodes].flatMap((child) =>
    normalize(child, doc)
  );
  const key = node.getAttribute('k');
  if (key && node.localName === 'span') return [keyed(doc, 'span', key)];
  let element: Element;
  if (key && node.localName === 'a') element = keyed(doc, 'a', key);
  else if (isFormatTag(node.localName))
    element = doc.createElement(node.localName);
  else return children;
  element.append(...children);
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

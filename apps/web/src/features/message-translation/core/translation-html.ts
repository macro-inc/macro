export type ExclusionRule<T> = {
  id: string;
  match: (node: T) => boolean;
  mode: 'translate' | 'atom' | 'skip';
};
export type ExclusionCounts = Record<string, { skip: number; atom: number }>;
export type TranslationBlock = { key: string; html: string };

export function countExclusion(
  counts: ExclusionCounts,
  id: string,
  mode: 'skip' | 'atom'
) {
  counts[id] ??= { skip: 0, atom: 0 };
  counts[id][mode] += 1;
}

/** The server validates keys. This boundary only creates inert allow-listed DOM. */
export function cleanTranslationHtml(html: string): Document {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const clean = document.implementation.createHTMLDocument('');
  const copy = (node: Node): Node => {
    if (!(node instanceof Element))
      return clean.createTextNode(
        node.nodeType === Node.TEXT_NODE ? (node.textContent ?? '') : ''
      );
    const tag = node.tagName.toLowerCase();
    if (!['b', 'strong', 'i', 'em', 's', 'u', 'a', 'span'].includes(tag))
      return clean.createTextNode(node.textContent ?? '');
    const element = clean.createElement(tag);
    const key = node.getAttribute('k');
    if (key && (tag === 'a' || tag === 'span')) element.setAttribute('k', key);
    element.append(...[...node.childNodes].map(copy));
    return element;
  };
  // The transport's paragraph is not imported: the original block owns structure.
  const root = parsed.body.firstElementChild;
  const children =
    root?.tagName === 'P' ? root.childNodes : parsed.body.childNodes;
  clean.body.append(...[...children].map(copy));
  return clean;
}

import { emailExclusionRules } from '../core/email-exclusions';
import type { TranslationTarget } from '../core/translation';
import {
  countExclusion,
  type ExclusionCounts,
  hasLetters,
  isFormatTag,
  normalizedHtml,
  normalizedReply,
} from '../core/translation-html';

const INLINE_TAGS = new Set(
  'a abbr b bdi bdo big cite del dfn em font i ins mark q s small span strike strong sub sup time u var'.split(
    ' '
  )
);

function ruleFor(node: Node) {
  return emailExclusionRules.find((rule) => rule.match(node));
}

function isInline(node: Node): boolean {
  if (!(node instanceof Element)) return true;
  const rule = ruleFor(node);
  if (rule) return rule.mode === 'atom';
  return (
    INLINE_TAGS.has(node.localName) && [...node.childNodes].every(isInline)
  );
}

/**
 * Email has no Lexical state: mark leaf text elements on a detached copy of the
 * sanitized HTML, then hand the rebuilt copy to the existing email renderer.
 */
export function htmlTranslationTarget(
  html: string,
  onChange: (html: string | undefined) => void
): TranslationTarget {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const exclusions: ExclusionCounts = {};
  const originals = new Map<string, Node>();
  const leaves: Element[] = [];
  const blocks: string[] = [];

  const keyed = (tag: 'span' | 'a', original: Node) => {
    const key = String(originals.size);
    originals.set(key, original);
    const element = doc.createElement(tag);
    element.setAttribute('k', key);
    return element;
  };

  // Atoms become placeholders and attributed wrappers keyed links, so the
  // rebuild restores their original element; bare b/i/s/u stay movable.
  const wire = (node: Node): Node[] => {
    if (!(node instanceof Element)) return [node.cloneNode()];
    const rule = ruleFor(node);
    if (rule) {
      countExclusion(exclusions, rule.id, 'atom');
      return [keyed('span', node)];
    }
    const plainFormat = isFormatTag(node.localName) && !node.attributes.length;
    const element = plainFormat
      ? doc.createElement(node.localName)
      : keyed('a', node);
    element.append(...[...node.childNodes].flatMap(wire));
    return [element];
  };

  const addLeaf = (leaf: Element) => {
    const content = doc.createElement('div');
    content.append(...[...leaf.childNodes].flatMap(wire));
    if (!hasLetters(content.textContent)) return;
    leaves.push(leaf);
    blocks.push(normalizedHtml(content));
  };

  // Mail clients put loose text beside blocks (Gmail's first line), so each
  // run of inline children in a mixed container gets a neutral span as its leaf.
  const collect = (container: Element) => {
    const children = [...container.childNodes];
    if (children.every(isInline)) {
      addLeaf(container);
      return;
    }
    let run: Node[] = [];
    const flush = () => {
      if (run.some((node) => hasLetters(node.textContent))) {
        const wrapper = doc.createElement('span');
        container.insertBefore(wrapper, run[0]);
        wrapper.append(...run);
        addLeaf(wrapper);
      }
      run = [];
    };
    for (const child of children) {
      const rule = ruleFor(child);
      if (rule?.mode === 'skip') {
        countExclusion(exclusions, rule.id, 'skip');
        flush();
      } else if (isInline(child)) run.push(child);
      else {
        flush();
        if (child instanceof Element) collect(child);
      }
    }
    flush();
  };
  collect(doc.body);

  // A keyed link is a shallow clone of its original wrapper; unknown keys keep only their text.
  const linkOrFormat = (tag: string, original: Node | undefined): Node => {
    if (tag !== 'a') return doc.createElement(tag);
    return original?.cloneNode(false) ?? doc.createDocumentFragment();
  };
  const rebuild = (node: Node): Node => {
    if (!(node instanceof Element))
      return doc.createTextNode(node.textContent ?? '');
    const original = originals.get(node.getAttribute('k') ?? '');
    if (node.localName === 'span')
      return original?.cloneNode(true) ?? doc.createTextNode('');
    const copy = linkOrFormat(node.localName, original);
    for (const child of node.childNodes) copy.appendChild(rebuild(child));
    return copy;
  };

  return {
    blocks,
    exclusions,
    apply(translations) {
      for (const [index, translation] of translations.entries()) {
        if (translation === null) continue;
        const nodes = normalizedReply(translation, doc).map(rebuild);
        leaves[index].replaceChildren(...nodes);
      }
      onChange(doc.documentElement.outerHTML);
    },
    restore() {
      onChange(undefined);
    },
  };
}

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

/** Elements other than bare b/i/s/u travel as keyed links so their original returns. */
function isKeyedWrapper(element: Element) {
  return !isFormatTag(element.localName) || element.attributes.length > 0;
}

/**
 * Keyed wrappers never nest: nested anchors would be split by every HTML
 * parser, so an element holding two is structure and its parts are leaves.
 */
function isInline(node: Node, insideWrapper = false): boolean {
  if (!(node instanceof Element)) return true;
  const rule = ruleFor(node);
  if (rule) return rule.mode === 'atom';
  const wrapper = isKeyedWrapper(node);
  if (!INLINE_TAGS.has(node.localName) || (wrapper && insideWrapper))
    return false;
  return [...node.childNodes].every((child) =>
    isInline(child, insideWrapper || wrapper)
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
  const leaves: { element: Element; original: Node[] }[] = [];
  const blocks: string[] = [];

  const keyed = (tag: 'span' | 'a', original: Node) => {
    const key = String(originals.size);
    originals.set(key, original);
    const element = doc.createElement(tag);
    element.setAttribute('k', key);
    return element;
  };

  const wire = (node: Node): Node[] => {
    if (!(node instanceof Element)) return [node.cloneNode()];
    const rule = ruleFor(node);
    if (rule) {
      countExclusion(exclusions, rule.id, 'atom');
      return [keyed('span', node)];
    }
    const element = isKeyedWrapper(node)
      ? keyed('a', node)
      : doc.createElement(node.localName);
    element.append(...[...node.childNodes].flatMap(wire));
    return [element];
  };

  const addLeaf = (leaf: Element) => {
    const content = doc.createElement('div');
    content.append(...[...leaf.childNodes].flatMap(wire));
    if (!hasLetters(content.textContent)) return;
    leaves.push({ element: leaf, original: [...leaf.childNodes] });
    blocks.push(normalizedHtml(content));
  };

  // Mail clients put loose text beside blocks (Gmail's first line), so each
  // run of inline children in a mixed container gets a neutral span as its leaf.
  const collect = (container: Element) => {
    const children = [...container.childNodes];
    if (children.every((child) => isInline(child))) {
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
    // Rebuild every leaf, so a block without a translation shows its original.
    apply(translations) {
      for (const [index, leaf] of leaves.entries()) {
        const translation = translations[index];
        const nodes = translation
          ? normalizedReply(translation, doc).map(rebuild)
          : leaf.original.map((node) => node.cloneNode(true));
        leaf.element.replaceChildren(...nodes);
      }
      onChange(doc.documentElement.outerHTML);
    },
    restore() {
      onChange(undefined);
    },
  };
}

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

/** Elements other than bare formatting tags travel as keyed links so their original returns. */
function isKeyedWrapper(element: Element) {
  return !isFormatTag(element.localName) || element.attributes.length > 0;
}

/** A link around a styled span is one keyed unit: follow wrappers that hold only the next. */
function innermostWrapper(element: Element): Element {
  const child = element.firstElementChild;
  const chained =
    element.childNodes.length === 1 &&
    child !== null &&
    !ruleFor(child) &&
    INLINE_TAGS.has(child.localName) &&
    isKeyedWrapper(child);
  return chained ? innermostWrapper(child) : element;
}

/** Shallow copies of a wrapper chain, with the translated label in the innermost one. */
function cloneWrapper(original: Element, label: Node[]): Node {
  const copy = original.cloneNode(false);
  const next = original.firstElementChild;
  const chained = next !== null && innermostWrapper(original) !== original;
  const content = chained ? [cloneWrapper(next, label)] : label;
  for (const node of content) copy.appendChild(node);
  return copy;
}

/**
 * Keyed wrappers never nest otherwise: HTML parsers split nested anchors, so
 * an element holding two is structure and its parts are leaves.
 */
function isInline(node: Node, insideWrapper = false): boolean {
  if (!(node instanceof Element)) return true;
  const rule = ruleFor(node);
  if (rule) return rule.mode === 'atom';
  if (!INLINE_TAGS.has(node.localName)) return false;
  if (!isKeyedWrapper(node))
    return [...node.childNodes].every((child) =>
      isInline(child, insideWrapper)
    );
  if (insideWrapper) return false;
  const label = innermostWrapper(node).childNodes;
  return [...label].every((child) => isInline(child, true));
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
    if (!isKeyedWrapper(node)) {
      const format = doc.createElement(node.localName);
      format.append(...[...node.childNodes].flatMap(wire));
      return [format];
    }
    const link = keyed('a', node);
    link.append(...[...innermostWrapper(node).childNodes].flatMap(wire));
    return [link];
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

  // Unknown keys keep only their text.
  const rebuild = (node: Node): Node => {
    if (!(node instanceof Element))
      return doc.createTextNode(node.textContent ?? '');
    const original = originals.get(node.getAttribute('k') ?? '');
    if (node.localName === 'span')
      return original?.cloneNode(true) ?? doc.createTextNode('');
    const children = [...node.childNodes].map(rebuild);
    if (node.localName === 'a' && original instanceof Element)
      return cloneWrapper(original, children);
    const copy =
      node.localName === 'a'
        ? doc.createDocumentFragment()
        : doc.createElement(node.localName);
    copy.append(...children);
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

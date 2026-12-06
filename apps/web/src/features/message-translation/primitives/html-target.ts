import { emailExclusionRules } from '../core/email-exclusions';
import type { TranslationTarget } from '../core/translation';
import {
  cleanTranslationHtml,
  countExclusion,
  type ExclusionCounts,
  type TranslationBlock,
} from '../core/translation-html';
import { translationBlocks } from '../queries/translate-segments';

const formats = new Set(['b', 'strong', 'i', 'em', 's', 'u']);

/** Email has no Lexical state. Walk a detached copy, then render its serialized HTML normally. */
export function htmlTranslationTarget(
  html: string,
  onChange: (html: string | undefined) => void
): TranslationTarget {
  const document = new DOMParser().parseFromString(html, 'text/html');
  const originals = new Map<string, Element>();
  const exclusions: ExclusionCounts = {};
  const blocks: TranslationBlock[] = [];
  const groups: {
    nodes: Node[];
    parts: { block: TranslationBlock; index?: number }[];
  }[] = [];
  const ruleFor = (node: Node) =>
    emailExclusionRules.find((rule) => rule.match(node));
  const inline = (node: Node): boolean =>
    node instanceof Text ||
    (node instanceof Element &&
      (ruleFor(node)?.mode === 'atom' ||
        ((node.tagName === 'A' ||
          (formats.has(node.tagName.toLowerCase()) &&
            !node.attributes.length)) &&
          [...node.childNodes].every(inline))));
  const parents = new Set<HTMLElement>();
  const walker = document.createTreeWalker(
    document.body,
    NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
    {
      acceptNode(node) {
        const rule = ruleFor(node);
        if (rule && rule.mode !== 'translate') {
          countExclusion(exclusions, rule.id, rule.mode);
          return NodeFilter.FILTER_REJECT;
        }
        return node instanceof Text
          ? NodeFilter.FILTER_ACCEPT
          : NodeFilter.FILTER_SKIP;
      },
    }
  );
  while (walker.nextNode()) {
    let parent = walker.currentNode.parentElement;
    while (parent && parent !== document.body && inline(parent))
      parent = parent.parentElement;
    if (parent) parents.add(parent);
  }
  const encode = (node: Node): Node => {
    if (!(node instanceof Element))
      return document.createTextNode(node.textContent ?? '');
    const rule = ruleFor(node);
    const element = document.createElement(
      rule ? 'span' : node.tagName.toLowerCase()
    );
    if (rule || node.tagName === 'A') {
      const key = `${rule ? 'a' : 'l'}${originals.size}`;
      originals.set(key, node);
      element.setAttribute('k', key);
      if (rule) element.setAttribute('translate', 'no');
    }
    if (!rule) element.append(...[...node.childNodes].map(encode));
    return element;
  };
  for (const parent of parents) {
    let nodes: Node[] = [];
    const flush = () => {
      if (!nodes.length) return;
      const content = document.createElement('p');
      content.append(...nodes.map(encode));
      if (/\p{L}/u.test(content.textContent ?? '')) {
        const parts = translationBlocks(content, `b${groups.length}`).map(
          (block) => ({
            block,
            index: /\p{L}/u.test(
              cleanTranslationHtml(block.html).body.textContent ?? ''
            )
              ? blocks.push(block) - 1
              : undefined,
          })
        );
        groups.push({ nodes, parts });
      }
      nodes = [];
    };
    for (const node of parent.childNodes) {
      if (ruleFor(node)?.mode !== 'skip' && inline(node)) nodes.push(node);
      else flush();
    }
    flush();
  }
  const rebuild = (node: Node): Node => {
    if (!(node instanceof Element))
      return document.createTextNode(node.textContent ?? '');
    const key = node.getAttribute('k');
    const original = key ? originals.get(key.slice(0, -6)) : undefined;
    if (original && node.tagName === 'SPAN') return original.cloneNode(true);
    const copy = original
      ? original.cloneNode(false)
      : document.createElement(node.tagName);
    for (const child of node.childNodes) copy.appendChild(rebuild(child));
    return copy;
  };
  return {
    blocks,
    exclusions,
    apply(translations) {
      const copy = document.cloneNode(true);
      if (!(copy instanceof Document)) return 0;
      // Resolve paths before sibling replacements change their indexes.
      const path = (node: Node): number[] =>
        node.parentNode
          ? [
              ...path(node.parentNode),
              Array.from<Node>(node.parentNode.childNodes).indexOf(node),
            ]
          : [];
      const copiedGroups = groups.map((group) =>
        group.nodes.map((node) =>
          path(node).reduce<Node>(
            (parent, index) => parent.childNodes[index],
            copy
          )
        )
      );
      for (const [groupIndex, group] of groups.entries()) {
        if (
          !group.parts.some(
            ({ index }) => index !== undefined && translations[index] != null
          )
        )
          continue;
        const copied = copiedGroups[groupIndex];
        const output = group.parts.flatMap(({ block, index }) =>
          [
            ...cleanTranslationHtml(
              (index === undefined ? undefined : translations[index]) ??
                block.html
            ).body.childNodes,
          ].map(rebuild)
        );
        const first = copied[0];
        if (!first?.parentNode) continue;
        for (const node of output) first.parentNode.insertBefore(node, first);
        for (const node of copied) node.parentNode?.removeChild(node);
      }
      onChange(copy.documentElement.outerHTML);
      return translations.filter((translation) => translation === null).length;
    },
    restore() {
      onChange(undefined);
    },
  };
}

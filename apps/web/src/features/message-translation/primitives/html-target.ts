import {
  countExclusion,
  type ExclusionCounts,
  type InlineSpan,
  isFormatTag,
  planBlocks,
  readBlock,
} from '../core/blocks';
import { emailExclusionRules } from '../core/email-exclusions';
import type { TranslationTarget } from '../core/translation';

/** Keep layout containers in place; only each leaf's inline children can change. */
export function htmlTranslationTarget(
  root: ShadowRoot | HTMLElement
): TranslationTarget {
  const originals = new Map<string, Element>();
  const exclusions: ExclusionCounts = {};
  const groups: {
    spans: InlineSpan[];
    parent: Node;
    nodes: Node[];
    current: Node[];
    after: Node | null;
  }[] = [];
  const encode = (node: Node): InlineSpan[] => {
    if (node instanceof Text) return [{ type: 'text', text: node.data }];
    if (!(node instanceof Element)) return [];
    const rule = emailExclusionRules.find((rule) => rule.match(node));
    if (rule) {
      countExclusion(exclusions, rule.id, rule.mode);
    }
    if (rule || node.tagName === 'A') {
      const key = `original${originals.size}`;
      originals.set(key, node);
      return [
        {
          type: 'key',
          key,
          atom: !!rule,
          children: rule ? [] : [...node.childNodes].flatMap(encode),
        },
      ];
    }
    const children = [...node.childNodes].flatMap(encode);
    const tag = node.tagName.toLowerCase();
    return isFormatTag(tag) ? [{ type: 'format', tag, children }] : children;
  };
  const isInline = (node: Node): boolean => {
    const rule = emailExclusionRules.find((rule) => rule.match(node));
    if (rule) return rule.mode === 'atom';
    if (node instanceof Text) return true;
    if (!(node instanceof Element)) return false;
    const plainFormat =
      isFormatTag(node.tagName.toLowerCase()) && node.attributes.length === 0;
    return (
      (node.tagName === 'A' || plainFormat) &&
      [...node.childNodes].every(isInline)
    );
  };
  const visit = (parent: Node) => {
    let nodes: Node[] = [];
    const flush = () => {
      if (!nodes.length) return;
      const spans = nodes.flatMap(encode);
      groups.push({
        spans,
        parent,
        nodes,
        current: nodes,
        after: nodes[nodes.length - 1].nextSibling,
      });
      nodes = [];
    };
    for (const node of parent.childNodes) {
      const rule = emailExclusionRules.find((rule) => rule.match(node));
      if (rule?.mode === 'skip') {
        flush();
        countExclusion(exclusions, rule.id, rule.mode);
        continue;
      }
      if (node instanceof Element && !rule && !isInline(node)) {
        flush();
        visit(node);
        continue;
      }
      nodes.push(node);
    }
    flush();
  };
  visit(root);
  const plan = planBlocks(groups.map(({ spans }) => spans));
  const createNode = (span: InlineSpan): Node => {
    if (span.type === 'text')
      return root.ownerDocument.createTextNode(span.text);
    if (span.type === 'key') {
      const original = originals.get(plan.origins.get(span.key) ?? '');
      if (!original) throw new Error('Missing original translation node');
      if (span.atom) return original.cloneNode(true);
      const copy = original.cloneNode(false);
      for (const child of span.children) copy.appendChild(createNode(child));
      return copy;
    }
    const node = root.ownerDocument.createElement(span.tag);
    for (const child of span.children) node.appendChild(createNode(child));
    return node;
  };
  const replace = (index: number, nodes: Node[]) => {
    const group = groups[index];
    if (group.after && group.after.parentNode !== group.parent) return;
    for (const node of group.current)
      if (node.parentNode === group.parent) group.parent.removeChild(node);
    for (const node of nodes) group.parent.insertBefore(node, group.after);
    group.current = nodes;
  };
  return {
    blocks: plan.blocks,
    exclusions,
    apply(translations) {
      const output = groups.map(() => [] as Node[]);
      let failed = 0;
      const changed = new Set<number>();
      for (const { block, group, requestIndex } of plan.parts) {
        const reply =
          requestIndex === undefined ? undefined : translations[requestIndex];
        let spans = reply === undefined ? undefined : readBlock(reply, block);
        if (reply !== undefined && !spans) failed += 1;
        if (reply !== undefined && spans) changed.add(group);
        spans ??= readBlock(block.html, block) ?? [];
        output[group].push(...spans.map(createNode));
      }
      for (const [index, nodes] of output.entries()) {
        if (changed.has(index)) replace(index, nodes);
        else replace(index, groups[index].nodes);
      }
      return failed;
    },
    restore() {
      for (const [index, group] of groups.entries())
        replace(index, group.nodes);
    },
  };
}

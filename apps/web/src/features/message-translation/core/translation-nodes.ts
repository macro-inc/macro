import {
  $isDecoratorNode,
  $isElementNode,
  $isTextNode,
  type LexicalNode,
} from 'lexical';
import type { ExclusionRule } from './translation-html';

type NodeRule = ExclusionRule<LexicalNode> & { types: readonly string[] };

/** One registry owns both HTML export behavior and exclusion telemetry. */
export const translationNodeRules: readonly NodeRule[] = [
  {
    id: 'inline-code',
    types: ['text'],
    mode: 'atom',
    match: (node) => $isTextNode(node) && node.hasFormat('code'),
  },
  { id: 'text', types: ['text'], mode: 'translate', match: () => true },
  {
    id: 'link',
    types: ['link', 'autolink'],
    mode: 'translate',
    match: () => true,
  },
  {
    id: 'text-block',
    types: ['paragraph', 'heading', 'listitem', 'quote', 'tablecell'],
    mode: 'translate',
    match: () => true,
  },
  {
    id: 'code-block',
    types: ['code', 'custom-code'],
    mode: 'skip',
    match: () => true,
  },
  { id: 'line-break', types: ['linebreak'], mode: 'atom', match: () => true },
  { id: 'equation', types: ['equation'], mode: 'atom', match: () => true },
  {
    id: 'mention',
    types: [],
    mode: 'atom',
    match: (node) => node.getType().includes('mention'),
  },
];

export function translationNodeRule(node: LexicalNode) {
  const rule = translationNodeRules.find(
    (rule) =>
      (!rule.types.length || rule.types.includes(node.getType())) &&
      rule.match(node)
  );
  if (rule) return rule;
  if ($isDecoratorNode(node))
    return {
      id: 'block-decorator',
      mode: node.isInline() ? 'atom' : 'skip',
    } as const;
  if ($isElementNode(node) && !node.isInline())
    return { id: 'container', mode: 'container' } as const;
  return { id: 'inline', mode: 'atom' } as const;
}

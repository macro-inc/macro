import { $isDecoratorNode, $isTextNode, type LexicalNode } from 'lexical';
import type { ExclusionRule } from './blocks';

export const lexicalExclusionRules: ExclusionRule<LexicalNode>[] = [
  {
    id: 'mention',
    mode: 'atom',
    match: (node) => node.getType().includes('mention'),
  },
  {
    id: 'inline-code',
    mode: 'atom',
    match: (node) => $isTextNode(node) && node.hasFormat('code'),
  },
  {
    id: 'code-block',
    mode: 'skip',
    match: (node) => node.getType() === 'code',
  },
  {
    id: 'equation',
    mode: 'atom',
    match: (node) => node.getType() === 'equation',
  },
  {
    id: 'line-break',
    mode: 'atom',
    match: (node) => node.getType() === 'linebreak',
  },
  { id: 'decorator', mode: 'atom', match: $isDecoratorNode },
];

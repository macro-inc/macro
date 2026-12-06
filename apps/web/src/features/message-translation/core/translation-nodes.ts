import {
  $isDecoratorNode,
  $isElementNode,
  $isTextNode,
  type LexicalNode,
} from 'lexical';

/** `translate` text is sent; an `atom` is kept as an opaque placeholder; `skip` is never sent. */
export type TranslationMode = 'translate' | 'atom' | 'skip';
export type TranslationRule = { id: string; mode: TranslationMode };

type NodeRule = TranslationRule & {
  types: readonly string[];
  match?: (node: LexicalNode) => boolean;
};

/** Overrides of the safe defaults below; rule ids name exclusion counts in telemetry. */
export const translationNodeRules: readonly NodeRule[] = [
  {
    id: 'inline-code',
    types: ['text'],
    mode: 'atom',
    match: (node) => $isTextNode(node) && node.hasFormat('code'),
  },
  { id: 'text', types: ['text', 'unlinked-text'], mode: 'translate' },
  { id: 'link', types: ['link', 'autolink'], mode: 'translate' },
  { id: 'line-break', types: ['linebreak'], mode: 'atom' },
  { id: 'code-block', types: ['code', 'custom-code'], mode: 'skip' },
];

/** Unlisted element blocks are containers, block decorators skip, and anything inline is an atom. */
export function translationRule(node: LexicalNode): TranslationRule {
  const rule = translationNodeRules.find(
    (rule) =>
      rule.types.includes(node.getType()) && (rule.match?.(node) ?? true)
  );
  if (rule) return rule;
  if (node.isInline()) return { id: 'inline', mode: 'atom' };
  if ($isDecoratorNode(node)) return { id: 'block-decorator', mode: 'skip' };
  return { id: 'block', mode: 'translate' };
}

/** A translation unit: a block whose children are all inline, such as a paragraph or list item. */
export function isLeafBlock(node: LexicalNode): boolean {
  return (
    $isElementNode(node) &&
    !node.isInline() &&
    node.getChildren().every((child) => child.isInline())
  );
}

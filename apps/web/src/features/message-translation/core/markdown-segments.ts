import {
  $getRoot,
  $isElementNode,
  $isTextNode,
  type EditorState,
  type LexicalNode,
} from 'lexical';
import type { SegmentRun } from './segments';

export type MarkdownTextRun = SegmentRun & { key: string };

// These labels can resolve differently from stored content. The canonical
// translation projection omits them while the rendered nodes stay intact.
const DECORATIVE_MENTIONS = new Set([
  'user-mention',
  'document-mention',
  'contact-mention',
  'date-mention',
  'group-mention',
  'agent-session-mention',
  'pr-mention',
  'booking-link-mention',
]);

/** Read one on-screen AST, including protected inline nodes as context placeholders. */
export function markdownTextRuns(state: EditorState): MarkdownTextRun[] {
  return state.read(() => {
    const runs: MarkdownTextRun[] = [];
    let block = 0;
    const append = (
      node: LexicalNode,
      text: string,
      protectedText: boolean
    ) => {
      runs.push({ key: node.getKey(), text, block, protected: protectedText });
    };
    const visit = (node: LexicalNode) => {
      const type = node.getType();
      if (DECORATIVE_MENTIONS.has(type)) {
        append(node, '', true);
        return;
      }
      if (type === 'code' || type === 'link' || type === 'autolink') {
        append(node, node.getTextContent(), true);
        return;
      }
      if ($isTextNode(node)) {
        const ordinary = type === 'text' || type === 'unlinked-text';
        append(
          node,
          node.getTextContent(),
          !ordinary || node.hasFormat('code')
        );
        return;
      }
      if ($isElementNode(node)) {
        if (!node.isInline()) block += 1;
        node.getChildren().forEach(visit);
        if (!node.isInline()) block += 1;
        return;
      }
      append(node, type === 'linebreak' ? '\n' : node.getTextContent(), true);
    };
    visit($getRoot());
    return runs;
  });
}

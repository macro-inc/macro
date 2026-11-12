import {
  $getRoot,
  $isElementNode,
  $isTextNode,
  type EditorState,
  type LexicalNode,
} from 'lexical';

export type MarkdownTextRun = { key: string; text: string };

/** Read the exact AST on screen, not a second parse or the shared mutable editor. */
export function markdownTextRuns(state: EditorState): MarkdownTextRun[] {
  return state.read(() => {
    const runs: MarkdownTextRun[] = [];
    const visit = (node: LexicalNode) => {
      const type = node.getType();
      if (type === 'code' || type === 'link' || type === 'autolink') return;
      if ($isTextNode(node)) {
        // Mention/decorator subclasses are not prose, even when they contain text.
        if (type !== 'text' && type !== 'unlinked-text') return;
        if (!node.hasFormat('code')) {
          runs.push({ key: node.getKey(), text: node.getTextContent() });
        }
        return;
      }
      if ($isElementNode(node)) node.getChildren().forEach(visit);
    };
    visit($getRoot());
    return runs;
  });
}

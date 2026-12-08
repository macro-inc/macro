import {
  $isClassedBlockNode,
  $isDocumentMentionNode,
  $isImageNode,
  $isVideoNode,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isElementNode,
  type LexicalEditor,
  type LexicalNode,
  type ParagraphNode,
} from 'lexical';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';

/** The text the user wrote, above the quoted thread a reply carries. */
export function $writtenText(): string {
  const lines: string[] = [];
  for (const node of $getRoot().getChildren()) {
    if ($isClassedBlockNode(node) && node.__classes.includes('macro_quote'))
      break;
    lines.push(node.getTextContent());
  }
  return lines.join('\n');
}

/** The editor's written text, kept current as it changes. */
export function createWrittenText(
  editor: Accessor<LexicalEditor | undefined>
): Accessor<string> {
  const [text, setText] = createSignal('');
  createEffect(() => {
    const current = editor();
    if (!current) return;
    setText(current.getEditorState().read($writtenText));
    onCleanup(
      current.registerUpdateListener(({ editorState }) => {
        setText(editorState.read($writtenText));
      })
    );
  });
  return text;
}

/** Replace the person's words while keeping the quoted thread intact. */
export function replaceWrittenText(editor: LexicalEditor, text: string) {
  editor.update(
    () => {
      const root = $getRoot();
      const quote = root
        .getChildren()
        .find(
          (node) =>
            $isClassedBlockNode(node) && node.__classes.includes('macro_quote')
        );
      const retained: LexicalNode[] = [];
      const retainEmbeddedContent = (node: LexicalNode) => {
        if (
          $isDocumentMentionNode(node) ||
          $isImageNode(node) ||
          $isVideoNode(node)
        ) {
          retained.push(node);
          node.remove();
        } else if ($isElementNode(node)) {
          for (const child of node.getChildren()) retainEmbeddedContent(child);
        }
      };
      for (const node of root.getChildren()) {
        if (node === quote) break;
        retainEmbeddedContent(node);
        node.remove();
      }
      let lastParagraph: ParagraphNode | undefined;
      for (const line of text.split('\n')) {
        const paragraph = $createParagraphNode().append($createTextNode(line));
        if (quote) quote.insertBefore(paragraph);
        else root.append(paragraph);
        lastParagraph = paragraph;
      }
      for (const node of retained) {
        const paragraph = $createParagraphNode().append(node);
        if (quote) quote.insertBefore(paragraph);
        else root.append(paragraph);
      }
      lastParagraph?.selectEnd();
    },
    { discrete: true }
  );
}

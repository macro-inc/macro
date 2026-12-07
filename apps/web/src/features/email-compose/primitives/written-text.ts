import { $isClassedBlockNode } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  type LexicalEditor,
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
      for (const node of root.getChildren()) {
        if (node === quote) break;
        node.remove();
      }
      let lastParagraph: ParagraphNode | undefined;
      for (const line of text.split('\n')) {
        const paragraph = $createParagraphNode().append($createTextNode(line));
        if (quote) quote.insertBefore(paragraph);
        else root.append(paragraph);
        lastParagraph = paragraph;
      }
      lastParagraph?.selectEnd();
    },
    { discrete: true }
  );
}

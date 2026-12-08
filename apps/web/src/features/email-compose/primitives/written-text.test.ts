import { $dfs } from '@lexical/utils';
import {
  $createClassedBlockNode,
  $createDocumentMentionNode,
  $createImageNode,
  $createVideoNode,
  $isDocumentMentionNode,
  $isImageNode,
  $isVideoNode,
} from '@macro-inc/lexical-core';
import { $createParagraphNode, $createTextNode, $getRoot } from 'lexical';
import { createRoot } from 'solid-js';
import { expect, it } from 'vitest';
import { createEmailEditor } from '../tests/editor';
import { createWrittenText, replaceWrittenText } from './written-text';

it('rewrites prose twice without losing embedded attachments, media, or quoted content', () => {
  const editor = createEmailEditor('Original prose');
  editor.update(
    () => {
      $getRoot().append(
        $createParagraphNode().append(
          $createTextNode('An attachment: '),
          $createDocumentMentionNode({
            documentId: 'document',
            documentName: 'attachment.pdf',
            blockName: 'pdf',
          }),
          $createImageNode({
            srcType: 'url',
            url: 'cid:picture',
            alt: 'Inline picture',
          }),
          $createVideoNode({ srcType: 'url', url: 'https://example.com/video' })
        )
      );
      $getRoot().append(
        $createClassedBlockNode({
          tag: 'div',
          classes: ['macro_quote'],
        }).append(
          $createParagraphNode().append($createTextNode('Quoted thread'))
        )
      );
    },
    { discrete: true }
  );
  const embedded = () =>
    editor.getEditorState().read(() =>
      $dfs()
        .map(({ node }) => node)
        .filter(
          (node) =>
            $isDocumentMentionNode(node) ||
            $isImageNode(node) ||
            $isVideoNode(node)
        )
        .map((node) => node.exportJSON())
    );
  const original = embedded();
  expect(original).toHaveLength(3);
  for (const prose of ['First rewrite', 'Second rewrite']) {
    replaceWrittenText(editor, prose);
    expect(embedded()).toEqual(original);
    expect(
      editor.getEditorState().read(() => $getRoot().getTextContent())
    ).toContain(prose);
    expect(
      editor
        .getEditorState()
        .read(() => $getRoot().getLastChildOrThrow().getTextContent())
    ).toBe('Quoted thread');
  }
});

it('follows what the user writes and leaves out the quoted thread', () => {
  const editor = createEmailEditor('Want to meet');
  editor.update(
    () => {
      const quote = $createClassedBlockNode({
        tag: 'div',
        classes: ['macro_quote', 'gmail_quote'],
      });
      quote.append(
        $createParagraphNode().append($createTextNode('Lunch tomorrow at 1pm?'))
      );
      $getRoot().append(quote);
    },
    { discrete: true }
  );

  const [text, dispose] = createRoot((dispose) => [
    createWrittenText(() => editor),
    dispose,
  ]);
  expect(text()).toBe('Want to meet');

  editor.update(
    () => {
      $getRoot().getFirstChildOrThrow().selectEnd().insertText(' Friday?');
    },
    { discrete: true }
  );
  expect(text()).toBe('Want to meet Friday?');
  dispose();
});

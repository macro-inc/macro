import { $createCodeNode, CodeNode } from '@lexical/code';
import { $createLinkNode, LinkNode } from '@lexical/link';
import {
  $createUserMentionNode,
  UserMentionNode,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createMarkdownTranslationTarget } from '../primitives/markdown-target';
import { markdownTextRuns } from './markdown-segments';

describe('channel AST translation', () => {
  it('replaces displayed prose while leaving the saved AST and protected nodes unchanged', () => {
    const editor = createEditor({
      nodes: [CodeNode, LinkNode, UserMentionNode],
    });
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append(
            $createTextNode('Bonjour ').toggleFormat('bold'),
            $createTextNode('monde'),
            $createTextNode('code').toggleFormat('code'),
            $createLinkNode('https://example.com').append(
              $createTextNode('Lien')
            ),
            $createUserMentionNode({
              userId: 'macro|user@example.com',
              email: 'user@example.com',
            })
          ),
          $createCodeNode().append($createTextNode('const a = 1'))
        );
      },
      { discrete: true }
    );
    const state = editor.getEditorState();
    const original = state.toJSON();
    const runs = markdownTextRuns(state);
    expect(runs.map((run) => run.text)).toEqual(['Bonjour ', 'monde']);
    createRoot((dispose) => {
      const source = createMarkdownTranslationTarget(() => state);
      source.target()?.apply(['Hello', '<b>world</b>']);
      expect(runs.map((run) => source.renderText(run.text, run.key))).toEqual([
        'Hello ',
        '<b>world</b>',
      ]);
      expect(state.toJSON()).toEqual(original);
      source.target()?.restore();
      expect(runs.map((run) => source.renderText(run.text, run.key))).toEqual([
        'Bonjour ',
        'monde',
      ]);
      dispose();
    });
  });
});

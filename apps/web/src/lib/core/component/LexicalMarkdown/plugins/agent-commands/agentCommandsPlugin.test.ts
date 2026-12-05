import { registerRichText } from '@lexical/rich-text';
import { InlineSearchNode } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  createEditor,
} from 'lexical';
import { afterEach, describe, expect, it } from 'vitest';
import { createMenuOperations } from '../../shared/inlineMenu';
import {
  agentCommandsPlugin,
  INSERT_AGENT_COMMAND_COMMAND,
  REMOVE_AGENT_COMMAND_SEARCH_COMMAND,
} from './agentCommandsPlugin';

const cleanups: (() => void)[] = [];
afterEach(() => cleanups.splice(0).forEach((cleanup) => cleanup()));

function setup(caretStyle = '') {
  const editor = createEditor({
    namespace: 'agent-slash-test',
    nodes: [InlineSearchNode],
    onError: (error) => {
      throw error;
    },
  });
  const root = document.createElement('div');
  root.contentEditable = 'true';
  document.body.append(root);
  editor.setRootElement(root);
  const menu = createMenuOperations();
  const unregisterRichText = registerRichText(editor);
  const unregisterPlugin = agentCommandsPlugin({ menu })(editor);
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      $getRoot().clear().append(paragraph);
      paragraph.select().setStyle(caretStyle);
    },
    { discrete: true }
  );
  root.dispatchEvent(new KeyboardEvent('keydown', { key: '/', bubbles: true }));
  cleanups.push(() => {
    unregisterPlugin();
    unregisterRichText();
    editor.setRootElement(null);
    root.remove();
  });
  return { editor, menu };
}

describe('agent slash trigger', () => {
  it('opens without advertised commands so skills can be selected', () => {
    const { editor, menu } = setup();
    editor.read(() => expect($getRoot().getTextContent()).toBe('/'));
    expect(menu.isOpen()).toBe(true);
  });

  it('keeps a colored caret’s search term in one search node', () => {
    const red = 'color: var(--md-text-red);';
    const { editor } = setup(red);
    editor.update(
      () => {
        const selection = $getSelection();
        if ($isRangeSelection(selection)) selection.insertText('re');
      },
      { discrete: true }
    );
    editor.read(() => {
      const nodes = $getRoot().getAllTextNodes();
      expect(
        nodes.map((node) => [node.getTextContent(), node.getStyle()])
      ).toEqual([['/re', red]]);
      expect(nodes[0]).toBeInstanceOf(InlineSearchNode);
    });
  });

  it.each([null, 'instructions'])(
    'inserts commands with an argument space only when needed (%s)',
    (inputHint) => {
      const { editor } = setup();
      editor.dispatchCommand(INSERT_AGENT_COMMAND_COMMAND, {
        name: 'review',
        description: 'Review code',
        inputHint,
      });
      editor.read(() => {
        expect($getRoot().getTextContent()).toBe(
          inputHint ? '/review ' : '/review'
        );
        expect(
          $getRoot()
            .getAllTextNodes()
            .some((node) => node instanceof InlineSearchNode)
        ).toBe(false);
      });
    }
  );

  it('removes the slash search before inserting skill or PR mentions', () => {
    const { editor } = setup();
    editor.dispatchCommand(REMOVE_AGENT_COMMAND_SEARCH_COMMAND, undefined);
    editor.read(() => expect($getRoot().getTextContent()).toBe(''));
  });
});

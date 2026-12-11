import { $generateHtmlFromNodes } from '@lexical/html';
import {
  $createListItemNode,
  $createListNode,
  $isListNode,
} from '@lexical/list';
import type { ElementTransformer } from '@lexical/markdown';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
  type LexicalEditor,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import {
  addChecklistMarkers,
  removeChecklistMarkers,
} from '../email-checklists';
import { NodeReplacements, SupportedNodeTypes } from '../node-list';
import { TASK_LIST_BAR_CLASS } from '../nodes/TaskListNode';
import {
  CUSTOM_TRANSFORMERS,
  ORDERED_LIST_ENTER,
} from '../transformers/customTransformers';
import {
  markdownToSerializedEditorStateWithIds,
  serializedEditorStateToMarkdown,
} from '../utils/markdown-state';

function makeEditor() {
  return createEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
    onError: console.error,
  });
}

function update(editor: LexicalEditor, fn: () => void): Promise<void> {
  return new Promise((resolve) => {
    editor.update(fn, { onUpdate: () => resolve() });
  });
}

function getCustomOrderedListTransformer(): ElementTransformer {
  const transformer = CUSTOM_TRANSFORMERS.find(
    (transformer): transformer is ElementTransformer =>
      transformer.type === 'element' && transformer.regExp.test('6. ')
  );

  if (!transformer) {
    throw new Error('Missing custom ordered list transformer');
  }

  return transformer;
}

function readOrderedList(editor: LexicalEditor) {
  return editor.getEditorState().read(() => {
    const [list] = $getRoot().getChildren();
    expect($isListNode(list)).toBe(true);
    if (!$isListNode(list)) {
      throw new Error('Expected converted node to be an ordered list');
    }
    return {
      listType: list.getListType(),
      start: list.getStart(),
      items: list.getChildren().map((item) => item.getTextContent()),
    };
  });
}

describe('custom ordered-list transformer', () => {
  it('keeps a non-1 start when replacing ListNode with TaskListNode', async () => {
    const editor = makeEditor();

    await update(editor, () => {
      $getRoot()
        .clear()
        .append($createListNode('number', 6).append($createListItemNode()));
    });

    expect(readOrderedList(editor)).toEqual({
      listType: 'number',
      start: 6,
      items: [''],
    });
  });

  it('starts a new list at the typed marker', async () => {
    const editor = makeEditor();

    await update(editor, () => {
      const paragraph = $createParagraphNode();
      const transformer = getCustomOrderedListTransformer();
      const match = '6. '.match(transformer.regExp);

      if (!match) {
        throw new Error('Expected ordered list marker to match');
      }

      $getRoot().clear().append(paragraph);
      transformer.replace(paragraph, [$createTextNode('Reply')], match, false);
    });

    expect(readOrderedList(editor)).toEqual({
      listType: 'number',
      start: 6,
      items: ['Reply'],
    });
  });

  it('starts a list at the typed marker on Enter without a trailing space', async () => {
    const editor = makeEditor();

    await update(editor, () => {
      const paragraph = $createParagraphNode();
      const match = '6.'.match(ORDERED_LIST_ENTER.regExp);

      if (!match) {
        throw new Error('Expected bare ordered list marker to match');
      }

      $getRoot().clear().append(paragraph);
      ORDERED_LIST_ENTER.replace(paragraph, [], match, false);
    });

    expect(readOrderedList(editor)).toEqual({
      listType: 'number',
      start: 6,
      items: [''],
    });
  });

  it('uses the incoming marker as the start when inserting before an ordered list', async () => {
    const editor = makeEditor();

    await update(editor, () => {
      const root = $getRoot();
      const paragraph = $createParagraphNode();
      const list = $createListNode('number', 3);
      const existingItem = $createListItemNode();
      const transformer = getCustomOrderedListTransformer();
      const match = '1. '.match(transformer.regExp);

      if (!match) {
        throw new Error('Expected ordered list marker to match');
      }

      root.clear();
      existingItem.append($createTextNode('Existing'));
      list.append(existingItem);
      root.append(paragraph, list);

      transformer.replace(
        paragraph,
        [$createTextNode('Incoming')],
        match,
        false
      );
    });

    expect(readOrderedList(editor)).toEqual({
      listType: 'number',
      start: 1,
      items: ['Incoming', 'Existing'],
    });
  });

  it('imports and exports a markdown list that starts after 1', () => {
    const state = markdownToSerializedEditorStateWithIds('6. Reply');
    const [list] = state.root.children;

    expect(list).toMatchObject({
      type: 'task-list',
      listType: 'number',
      start: 6,
    });
    expect(serializedEditorStateToMarkdown(state)).toBe('6. Reply');
  });
});

describe('ordered-list marker length', () => {
  it('keeps a number longer than 9 digits as paragraph text', () => {
    const markdown = '100012345678921. Shows as the account owner.';
    const state = markdownToSerializedEditorStateWithIds(markdown);

    expect(state.root.children.map((node) => node.type)).toEqual(['paragraph']);
    expect(serializedEditorStateToMarkdown(state)).toBe(markdown);
  });

  it.each([
    ['9. foo', 9],
    ['123456789. foo', 123456789],
  ])('still makes a numbered list of %s', (markdown, start) => {
    const [list] = markdownToSerializedEditorStateWithIds(markdown).root
      .children;

    expect(list).toMatchObject({ listType: 'number', start });
  });

  it('does not start a list on Enter after a marker longer than 9 digits', () => {
    expect('1234567890.'.match(ORDERED_LIST_ENTER.regExp)).toBeNull();
    expect('123456789.'.match(ORDERED_LIST_ENTER.regExp)).not.toBeNull();
  });
});

describe('check list HTML export', () => {
  it('leaves the task-list bar out of copied HTML', async () => {
    const editor = makeEditor();

    await update(editor, () => {
      $getRoot()
        .clear()
        .append(
          $createListNode('check').append(
            $createListItemNode().append($createTextNode('Todo'))
          )
        );
    });

    const html = editor.read(() => $generateHtmlFromNodes(editor));

    expect(html).toContain('<ul');
    expect(html).toContain('Todo');
    expect(html).not.toContain(TASK_LIST_BAR_CLASS);
    expect(html).not.toContain('data-email-checkbox');
    expect(html).not.toContain('☐');
  });
});

describe('email checklist markers', () => {
  it('marks leaf check items once, keeping nested and ordinary lists intact', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<ul __lexicalListType="check"><li aria-checked="false">Todo</li><li><ul __lexicalListType="check"><li aria-checked="true"><strong>Done</strong></li></ul></li></ul><ul><li>Bullet</li></ul><ol start="3"><li>Number</li></ol>';
    addChecklistMarkers(root);
    addChecklistMarkers(root);

    expect(
      Array.from(root.querySelectorAll('[data-email-checkbox]')).map(
        (marker) => [
          marker.getAttribute('data-email-checkbox'),
          marker.textContent,
        ]
      )
    ).toEqual([
      ['unchecked', '☐ '],
      ['checked', '☑ '],
    ]);
    expect(root.querySelector('strong')?.textContent).toBe('Done');
    expect(root.querySelector('ol')?.outerHTML).toBe(
      '<ol start="3"><li>Number</li></ol>'
    );
    expect(root.querySelectorAll('ul')[2].outerHTML).toBe(
      '<ul><li>Bullet</li></ul>'
    );
    expect(root.querySelector('ul')?.style.listStyleType).toBe('none');
  });

  it('restores checked state from sanitized markers without retaining marker text', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<ul __lexicallisttype="check"><li><span data-email-checkbox="checked">☑ </span><b>Done</b></li><li><span data-email-checkbox="unchecked">☐ </span>Todo</li></ul>';
    removeChecklistMarkers(root);
    removeChecklistMarkers(root);
    expect(
      Array.from(root.querySelectorAll('li')).map((item) => [
        item.getAttribute('aria-checked'),
        item.textContent,
      ])
    ).toEqual([
      ['true', 'Done'],
      ['false', 'Todo'],
    ]);
    expect(root.querySelector('[data-email-checkbox]')).toBeNull();
    addChecklistMarkers(root);
    expect(root.querySelectorAll('[data-email-checkbox]')).toHaveLength(2);
    expect(root.textContent).toBe('☑ Done☐ Todo');
  });
});

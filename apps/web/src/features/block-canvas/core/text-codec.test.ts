import type { SerializedEditorState } from 'lexical';
import { expect, it } from 'vitest';
import {
  plainRichText,
  richTextAlign,
  richTextPlainText,
  serializeCanvasTextState,
  styledRichText,
  validCanvasText,
  withRichTextAlign,
} from './text-codec';

it('preserves unfinished mention searches as text without persisting picker state', () => {
  const state = JSON.parse(plainRichText('@Ada'));
  state.root.children[0].children[0].type = 'inline-search';
  state.root.children[0].children[0].format = 1;
  const saved = JSON.parse(serializeCanvasTextState(state));
  expect(saved.root.children[0].children[0]).toMatchObject({
    type: 'text',
    text: '@Ada',
    format: 1,
  });
  expect(state.root.children[0].children[0].type).toBe('inline-search');
});

it('retains complete mention nodes as part of the serialized string', () => {
  const state = JSON.parse(plainRichText());
  state.root.children[0].children = [
    {
      type: 'user-mention',
      version: 1,
      userId: 'user-1',
      email: 'ada@example.com',
      displayName: 'Ada',
    },
    {
      type: 'document-mention',
      version: 1,
      documentId: 'doc-1',
      documentName: 'Spec',
      blockName: 'write',
    },
  ];
  const saved = serializeCanvasTextState(state as SerializedEditorState);
  expect(typeof saved).toBe('string');
  expect(JSON.parse(saved)).toEqual(state);
  expect(validCanvasText(saved)).toBe(true);
  expect(richTextPlainText(saved).trim()).not.toBe('');
});

it('validates the editor envelope and bounds tree depth, node count and text size', () => {
  expect(validCanvasText(plainRichText('First\nSecond', 'center'))).toBe(true);
  expect(richTextPlainText(plainRichText('First\nSecond'))).toBe(
    'First\nSecond'
  );
  expect(richTextPlainText(plainRichText(' \n ')).trim()).toBe('');
  for (const invalid of [
    '',
    '{broken',
    '{}',
    JSON.stringify({ root: { type: 'root', version: 1 } }),
    plainRichText('x'.repeat(100_001)),
    'x'.repeat(2_000_001),
  ])
    expect(validCanvasText(invalid)).toBe(false);
  let child: unknown = { type: 'text', version: 1, text: 'Deep' };
  for (let i = 0; i < 65; i++)
    child = { type: 'paragraph', version: 1, children: [child] };
  expect(
    validCanvasText(
      JSON.stringify({ root: { type: 'root', version: 1, children: [child] } })
    )
  ).toBe(false);
  expect(
    validCanvasText(
      JSON.stringify({
        root: {
          type: 'root',
          version: 1,
          children: Array.from({ length: 10_000 }, () => ({
            type: 'paragraph',
            version: 1,
            children: [],
          })),
        },
      })
    )
  ).toBe(false);
});

it('aligns every block of the text, list items included, and reads it back', () => {
  const state = JSON.parse(plainRichText('Title\nBody'));
  const item = (text: string) => ({
    type: 'listitem',
    version: 1,
    format: '',
    indent: 0,
    direction: null,
    value: 1,
    children: [{ type: 'text', version: 1, text, format: 1 }],
  });
  state.root.children.push({
    type: 'list',
    version: 1,
    format: '',
    indent: 0,
    direction: null,
    listType: 'bullet',
    start: 1,
    tag: 'ul',
    children: [item('One'), item('Two')],
  });
  const content = JSON.stringify(state);
  expect(richTextAlign(content)).toBe('left');

  const centered = withRichTextAlign(content, 'center');
  expect(richTextAlign(centered)).toBe('center');
  expect(richTextPlainText(centered)).toBe(richTextPlainText(content));
  // Text keeps its own format, which is its marks (bold here), not alignment.
  const list = JSON.parse(centered).root.children[2];
  expect(list.children[1].format).toBe('center');
  expect(list.children[1].children[0].format).toBe(1);

  const mixed = JSON.parse(centered);
  mixed.root.children[0].format = 'right';
  expect(richTextAlign(JSON.stringify(mixed))).toBeUndefined();
});

it('reads a list Lexical made from aligned lines as aligned like them', () => {
  const state = JSON.parse(plainRichText('Title'));
  state.root.children[0].format = 'center';
  const item = (children: unknown[]) => ({
    type: 'listitem',
    version: 1,
    format: 'center',
    indent: 0,
    direction: null,
    value: 1,
    children,
  });
  const list = (children: unknown[]) => ({
    type: 'list',
    version: 1,
    format: '',
    indent: 0,
    direction: null,
    listType: 'bullet',
    start: 1,
    tag: 'ul',
    children,
  });
  // Lexical aligns the items it makes, and leaves the lists unaligned; an
  // item that only wraps a nested list holds no line of its own.
  state.root.children.push(
    list([
      item([{ type: 'text', version: 1, text: 'One', format: 0 }]),
      { ...item([list([item([{ type: 'text', text: 'Two' }])])]), format: '' },
    ])
  );

  expect(richTextAlign(JSON.stringify(state))).toBe('center');
});

it('reads and aligns the task lists the editor saves like any list', () => {
  const state = JSON.parse(plainRichText('Title'));
  const item = (children: unknown[]) => ({
    type: 'listitem',
    version: 1,
    format: '',
    indent: 0,
    direction: null,
    value: 1,
    children,
  });
  const taskList = (children: unknown[]) => ({
    type: 'task-list',
    version: 1,
    format: '',
    indent: 0,
    direction: null,
    listType: 'check',
    start: 1,
    tag: 'ul',
    children,
  });
  const line = (text: string) => ({ type: 'text', version: 1, text });
  state.root.children.push(
    taskList([
      item([line('One')]),
      item([taskList([item([line('Two')]), item([line('Three')])])]),
    ])
  );
  const content = JSON.stringify(state);

  expect(richTextPlainText(content)).toBe('Title\nOne\nTwo\nThree');
  const centered = withRichTextAlign(content, 'center');
  expect(richTextAlign(centered)).toBe('center');
  const nested = JSON.parse(centered).root.children[1].children[1].children[0];
  expect(nested.children[1].format).toBe('center');
});

it('sets every line of styled text in bold and italic, keeping its words', () => {
  const content = styledRichText('One\nTwo', { bold: true, italic: true });
  expect(validCanvasText(content)).toBe(true);
  expect(richTextPlainText(content)).toBe('One\nTwo');
  const formats = (
    JSON.parse(content) as SerializedEditorState
  ).root.children.flatMap((paragraph) =>
    'children' in paragraph
      ? (paragraph.children as { format: number }[]).map((leaf) => leaf.format)
      : []
  );
  // Lexical's bits: bold 1, italic 2.
  expect(formats).toEqual([3, 3]);
});

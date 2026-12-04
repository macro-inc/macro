import { createHeadlessEditor } from '@lexical/headless';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import type { SerializedEditorState, SerializedLexicalNode } from 'lexical';
import { describe, expect, it } from 'vitest';
import { NodeReplacements, SupportedNodeTypes } from '../node-list';
import { INTERNAL_TRANSFORMERS } from '../transformers';
import { E_TABLE_NODE, isolatePipeTables } from '../transformers/tables';
import {
  markdownToSerializedEditorStateWithIds,
  serializedEditorStateToMarkdown,
} from '../utils/markdown-state';

// What `Document.setContent` parses a body with (ai-editing-worker
// `prepareMarkdownBody`); `documents.create({markdown})` goes through
// `markdownToSerializedEditorStateWithIds`.
const BODY_IMPORT_TRANSFORMERS = [...INTERNAL_TRANSFORMERS, E_TABLE_NODE];

function importBody(markdown: string): SerializedEditorState {
  const editor = createHeadlessEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
  });
  editor.update(
    () => {
      $convertFromMarkdownString(
        isolatePipeTables(markdown),
        BODY_IMPORT_TRANSFORMERS
      );
    },
    { discrete: true }
  );
  return editor.getEditorState().toJSON();
}

function exportBody(state: SerializedEditorState): string {
  const editor = createHeadlessEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
  });
  return editor
    .parseEditorState(state)
    .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS));
}

type Block =
  | { list: string; start: number; items: string[] }
  | { table: string[][] }
  | { paragraph: string };

function textOf(node: SerializedLexicalNode): string {
  if ('text' in node && typeof node.text === 'string') return node.text;
  if ('children' in node && Array.isArray(node.children)) {
    return node.children
      .map((child: SerializedLexicalNode) => textOf(child))
      .join('');
  }
  return '';
}

/** The top-level blocks, reduced to what nesting a table can get wrong. */
function blocks(state: SerializedEditorState): Block[] {
  return state.root.children.map((node): Block => {
    const element = node as SerializedLexicalNode & {
      children: SerializedLexicalNode[];
      listType?: string;
      start?: number;
    };
    if (node.type === 'table') {
      return {
        table: element.children.map((row) =>
          (row as typeof element).children.map((cell) => textOf(cell))
        ),
      };
    }
    if (node.type === 'list' || node.type === 'task-list') {
      return {
        list: element.listType ?? '',
        start: element.start ?? 1,
        items: element.children.map((item) => textOf(item)),
      };
    }
    return { paragraph: textOf(node) };
  });
}

const BULLET = [
  '- item intro:',
  '',
  '  | A | B |',
  '  |---|---|',
  '  | 1 | 2 |',
  '',
  '- next item',
].join('\n');

const BULLET_BLOCKS: Block[] = [
  { list: 'bullet', start: 1, items: ['item intro:'] },
  {
    table: [
      ['A', 'B'],
      ['1', '2'],
    ],
  },
  { list: 'bullet', start: 1, items: ['next item'] },
];

const ORDERED = [
  '1. first',
  '2. second:',
  '',
  '   | A | B |',
  '   | --- | --- |',
  '   | 1 | 2 |',
  '',
  '3. third',
  '4. fourth',
].join('\n');

const ORDERED_BLOCKS: Block[] = [
  { list: 'number', start: 1, items: ['first', 'second:'] },
  {
    table: [
      ['A', 'B'],
      ['1', '2'],
    ],
  },
  { list: 'number', start: 3, items: ['third', 'fourth'] },
];

const TWO_LEVELS = [
  '- outer',
  '  - inner:',
  '',
  '    | A | B |',
  '    |---|---|',
  '    | 1 | 2 |',
  '',
  '- after',
].join('\n');

const TWO_LEVELS_BLOCKS: Block[] = [
  { list: 'bullet', start: 1, items: ['outer', 'inner:'] },
  {
    table: [
      ['A', 'B'],
      ['1', '2'],
    ],
  },
  { list: 'bullet', start: 1, items: ['after'] },
];

describe('a table nested in a list item, created from markdown', () => {
  it('hoists a table in a bullet item after that item', () => {
    expect(blocks(markdownToSerializedEditorStateWithIds(BULLET))).toEqual(
      BULLET_BLOCKS
    );
  });

  it('hoists a table in an ordered item and keeps the numbering', () => {
    expect(blocks(markdownToSerializedEditorStateWithIds(ORDERED))).toEqual(
      ORDERED_BLOCKS
    );
  });

  it('hoists a table two list levels deep to the top level', () => {
    expect(blocks(markdownToSerializedEditorStateWithIds(TWO_LEVELS))).toEqual(
      TWO_LEVELS_BLOCKS
    );
  });

  it('round-trips the hoisted shape stably', () => {
    for (const source of [BULLET, ORDERED, TWO_LEVELS]) {
      const state = markdownToSerializedEditorStateWithIds(source);
      const first = serializedEditorStateToMarkdown(state);
      const reimported = markdownToSerializedEditorStateWithIds(first);
      expect(blocks(reimported)).toEqual(blocks(state));
      expect(serializedEditorStateToMarkdown(reimported)).toBe(first);
    }
  });
});

describe('a table nested in a list item, written with setContent', () => {
  it('hoists a table in a bullet item after that item', () => {
    expect(blocks(importBody(BULLET))).toEqual(BULLET_BLOCKS);
  });

  it('hoists a table in an ordered item and keeps the numbering', () => {
    expect(blocks(importBody(ORDERED))).toEqual(ORDERED_BLOCKS);
  });

  it('hoists a table two list levels deep to the top level', () => {
    expect(blocks(importBody(TWO_LEVELS))).toEqual(TWO_LEVELS_BLOCKS);
  });

  it('round-trips the hoisted shape stably', () => {
    for (const source of [BULLET, ORDERED, TWO_LEVELS]) {
      const state = importBody(source);
      const first = exportBody(state);
      const reimported = importBody(first);
      expect(blocks(reimported)).toEqual(blocks(state));
      expect(exportBody(reimported)).toBe(first);
    }
  });

  it('keeps an indented pipe line that is not a table as text', () => {
    expect(blocks(importBody('- item\n\n  | just text |\n\n- next'))).toEqual([
      { list: 'bullet', start: 1, items: ['item'] },
      { paragraph: '  | just text |' },
      { list: 'bullet', start: 1, items: ['next'] },
    ]);
  });
});
